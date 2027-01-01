//! Makes the files for OBody NG and OSkin NG from the rules.
//!
//! For children both engines trust only the flag of the race, which some mods remove. They also
//! find an NPC by the records that it was made from, and give random looks to everybody without a
//! rule. So each file itself keeps out everybody who is not surely an adult. That has no setting.
use crate::kinds;
use crate::others::{OBODY, OLD, OSKIN, OWN, Others};
use crate::paints::{Paints, bodies_of};
use crate::rules::{Rules, Sex, Source, is_person, is_ube, lists, sex};
use crate::skins::{self, Skin, people_of};
use crate::why::some;
use crate::{check, presets};
use atrium_plugins::{Game, Id, Npc};
use serde::Serialize;
use shared::bodies::{self, Body};
use shared::bodies_of_preset;
use shared::project::Preset;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::Path;
use std::{fs, io};

/// IDs without the load order, by plugin.
type Ids = BTreeMap<String, Vec<String>>;

#[derive(Serialize)]
struct ForObody<'a> {
    #[serde(rename = "npcFormID")]
    npcs: BTreeMap<String, BTreeMap<String, Vec<String>>>,
    #[serde(rename = "blacklistedNpcsFormID")]
    left_out: Ids,
    #[serde(
        rename = "blacklistedPresetsFromRandomDistribution",
        skip_serializing_if = "<[_]>::is_empty"
    )]
    not_by_chance: &'a [String],
}

#[derive(Serialize)]
struct ForOskin<'a> {
    #[serde(rename = "skinRules", serialize_with = "in_order")]
    rules: Vec<(String, SkinRule<'a>)>,
    #[serde(
        rename = "blacklistedSkinsFromRandomDistribution",
        skip_serializing_if = "<[_]>::is_empty"
    )]
    not_by_chance: &'a [String],
}

#[derive(Default, Serialize)]
struct SkinRule<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    sex: Option<Sex>,
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    race: &'a [String],
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    class: &'a [String],
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    faction: &'a [String],
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    keyword: &'a [String],
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    plugin: BTreeSet<&'a str>,
    #[serde(rename = "npcFormID", skip_serializing_if = "Ids::is_empty")]
    npcs: Ids,
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    skins: &'a [String],
    #[serde(rename = "gameSkin", skip_serializing_if = "std::ops::Not::not")]
    game_skin: bool,
}

/// The first rule that fits counts, so the order must stay.
fn in_order<S: serde::Serializer>(rules: &[(String, SkinRule)], to: S) -> Result<S::Ok, S::Error> {
    to.collect_map(rules.iter().map(|(name, rule)| (name, rule)))
}

#[derive(Default)]
pub struct Files {
    obody: String,
    oskin: String,
    pub left_out: usize,
    /// Names in other files of OBody NG that no NPC was found for.
    pub not_found: Vec<String>,
    /// If somebody has no shape, and no skin, by any file, so that OBody NG and OSkin NG choose one.
    pub by_chance: [bool; 2],
}

/// An error if nobody knows for sure who is a child. Ask this before anything is chosen.
pub fn can_read(game: &Game) -> Result<(), String> {
    if game.plugins.is_empty() {
        return Err("No active plugin is in the Data folder. Nothing was written.".into());
    }
    let broken = game.plugins.iter().filter(|p| p.broken);
    let broken: Vec<_> = broken.map(|p| p.name.clone()).collect();
    let (what, them) = match &broken[..] {
        [] => return Ok(()),
        [one] => (format!("{one} is damaged"), "it"),
        _ => (format!("Damaged plugins: {}", some(&broken)), "them"),
    };
    Err(format!(
        "{what}. Nobody knows which people in {them} are children, so nobody gets a look. \
         Turn {them} off in Plugins, or install the mod again."
    ))
}

/// `all` are the presets that OBody NG knows, and `packs` the skins. An error
/// if a child could be reached. `chosen` has each person whom our dice were thrown for, with their
/// preset or none. It is None without OBody NG, and then its file only says who must never get a shape: with
/// thousands of people and hundreds of presets the rest is 30 MB that nobody reads.
pub fn make(
    game: &Game,
    rules: &Rules,
    all: &[&Preset],
    packs: &[Skin],
    others: &Others,
    chosen: Option<&HashMap<Id, Option<&str>>>,
    with_their_skin: &HashSet<Id>,
) -> Result<Files, String> {
    let people: Vec<_> = game.adults().filter(|npc| is_person(game, npc)).collect();
    let left_out: Vec<_> = game.left_out().map(|npc| npc.id).collect();
    let mut files = Files {
        left_out: left_out.len(),
        not_found: others.not_found(&people),
        ..Files::default()
    };

    // For each rule the presets that OBody NG has for women and for men.
    let usable = |sex, names: &[String]| -> Vec<String> {
        let known = all.iter().filter(|p| presets::sex(p) == sex);
        let names = names.iter();
        names
            .filter(|name| known.clone().any(|p| p.name == **name))
            .cloned()
            .collect()
    };
    let usable: Vec<_> = rules
        .rules
        .iter()
        .map(|rule| [Sex::Female, Sex::Male].map(|sex| usable(sex, &rule.shapes[sex as usize])))
        .collect();

    let mut shapes: BTreeMap<_, BTreeMap<_, _>> = BTreeMap::new();
    let mut skinned: Vec<Vec<&Npc>> = vec![Vec::new(); rules.rules.len()];
    // OBody NG would add its shape to that of RaceMenu.
    let mut without_shape = left_out.clone();
    let mut without_skin = left_out.clone();
    for npc in people {
        let ends = rules.ends(game, npc);
        let fitting = rules.fitting(game, npc).into_iter();
        let fitting: Vec<_> = fitting.map(|(at, _)| at).collect();
        let people = people_of(game, npc);
        let has_skin =
            |name: &String| skins::find(packs, name).is_some_and(|skin| skin.is_for(&people));
        let skin = fitting
            .iter()
            .find(|at| rules.rules[**at].skins.iter().any(has_skin));
        // Both give something by chance to whoever has no rule, so their files name whoever a rule is
        // not meant for, such as followers. One of ours for OSkin NG would even reach them.
        let is_left_out = |gives: &dyn Fn(usize) -> bool| {
            let mut all = rules.rules.iter().enumerate();
            all.any(|(at, rule)| gives(at) && !fitting.contains(&at) && rule.is_for(game, npc))
        };
        let sex = sex(game, npc);
        let has_theirs = with_their_skin.contains(&npc.id);
        let gives = |at: usize| {
            let rule = &rules.rules[at];
            !rule.skins.is_empty() && (rule.source == Source::User || !has_theirs)
        };
        if let Some(at) = skin {
            skinned[*at].push(npc);
        } else if ends || is_left_out(&gives) {
            without_skin.push(npc.id);
        } else if !has_theirs {
            files.by_chance[1] |= sex.is_some_and(|sex| !others.skins.off[sex as usize]);
        }
        let usable = |at: usize| sex.map_or(&[][..], |sex| &usable[at][sex as usize]);
        let mut names = fitting.iter().map(|at| (usable(*at), *at));
        let names = names.find(|(names, _)| !names.is_empty());
        if ends && names.is_none() {
            without_shape.push(npc.id);
            continue;
        }
        let Some(sex) = sex else { continue };
        if others.single(game, npc, sex).is_some() {
            continue;
        }
        if others.bodygen.shapes(game, npc, sex) {
            without_shape.push(npc.id);
            continue;
        }
        let has_theirs = others.group(game, npc, sex).is_some();
        let Some((names, at)) = names else {
            if !has_theirs && is_left_out(&|at| !usable(at).is_empty()) {
                without_shape.push(npc.id);
            } else {
                files.by_chance[0] |= !has_theirs && !others.is_off(sex) && !is_ube(game, npc);
            }
            continue;
        };
        let source = rules.rules[at].source;
        if source != Source::User && has_theirs {
            continue;
        }
        if source == Source::General && rules.is_too_old(game, npc) {
            without_shape.push(npc.id);
            continue;
        }
        let Some(chosen) = chosen else { continue };
        let names = match chosen.get(&npc.id) {
            Some(None) => {
                without_shape.push(npc.id);
                continue;
            }
            Some(Some(one)) if names.iter().any(|name| name == one) => vec![(*one).to_owned()],
            _ => names.to_vec(),
        };
        let (plugin, id) = local(game, npc.id);
        shapes.entry(plugin).or_default().insert(id, names);
    }
    files.obody = json(&ForObody {
        npcs: shapes,
        left_out: by_plugin(game, &without_shape),
        not_by_chance: &rules.without.presets,
    });

    let mut skins = Vec::new();
    // Without a name in it, this rule would be about everybody.
    if !without_skin.is_empty() {
        let game_skin = SkinRule {
            npcs: by_plugin(game, &without_skin),
            game_skin: true,
            ..SkinRule::default()
        };
        skins.push(("Atrium: stay as they are".to_owned(), game_skin));
    }
    for (rule, npcs) in rules.rules.iter().zip(&skinned) {
        // OSkin NG gives the rest a skin by itself, and would ask our rule before those of others.
        if npcs.is_empty() || rule.source != Source::User && !others.skins.is_empty() {
            continue;
        }
        let who = &rule.who;
        // It would have to name these people, and that changes those with a skin of their own too. They
        // get one of the skins for everybody.
        if who.only.is_some() && rule.source == Source::General {
            continue;
        }
        // OSkin NG has one list for factions and one for races, wants somebody who fits both, and has
        // none for those who are left out.
        let (groups, races) = (&who.of_groups, &who.of_races);
        let mut both = !groups.is_empty() && !races.is_empty();
        let (mut faction, mut race) = (&who.factions, &who.races);
        for (list, of_groups) in [(&mut faction, groups), (&mut race, races)] {
            if !both && list.is_empty() {
                *list = of_groups;
            } else {
                both |= !of_groups.is_empty();
            }
        }
        let ids: Vec<_> = npcs.iter().map(|npc| npc.id).collect();
        let homes = ids.iter().filter_map(|id| game.home(*id));
        let new = SkinRule {
            sex: who.sex,
            race,
            class: &who.classes,
            faction,
            keyword: &who.keywords,
            // Always there. Else the rule would reach children of a mod that is added later.
            plugin: homes.map(|home| home.name.as_str()).collect(),
            // Naming NPCs also changes those that bring a skin of their own, so only on request.
            npcs: if who.npcs.is_empty() && who.only.is_none() && rule.except.is_none() && !both {
                Ids::new()
            } else {
                by_plugin(game, &ids)
            },
            skins: &rule.skins,
            game_skin: false,
        };
        skins.push((format!("Atrium: {}", rule.name), new));
    }
    files.oskin = json(&ForOskin {
        rules: skins,
        not_by_chance: &rules.without.skins,
    });
    Ok(files)
}

fn json(value: &impl Serialize) -> String {
    serde_json::to_string(value).expect("only texts, lists and maps with texts as keys")
}

/// The plugin of an ID, and the ID in it as both engines want it.
fn local(game: &Game, id: Id) -> (String, String) {
    let text = game.text_id(id);
    let (id, plugin) = text.split_once('~').unwrap_or((&text, ""));
    (plugin.to_owned(), format!("{:0>6}", &id[2..]))
}

fn by_plugin(game: &Game, ids: &[Id]) -> Ids {
    let mut all = Ids::new();
    for (plugin, id) in ids.iter().map(|id| local(game, *id)) {
        all.entry(plugin).or_default().push(id);
    }
    all
}

pub fn no_such(rule: &str, what: &str, name: &str) -> String {
    // `*women/slim/petite` are all of this kind for women.
    let of = name
        .strip_prefix('*')
        .map(|of| of.split_once('/').unwrap_or((of, "")));
    let Some((sex @ ("" | "women" | "men"), kind)) = of else {
        return format!("{rule}: there is no {what} \"{name}\"");
    };
    let mut meant = what.to_owned();
    if !kind.is_empty() {
        let names: Vec<_> = kind.split('/').map(kinds::name_of).collect();
        meant += &format!(" of the type \"{}\"", names.join(", "));
    }
    if !sex.is_empty() {
        meant += &format!(" for {sex}");
    }
    format!("{rule}: there is no {meant} that fits and is turned on")
}

/// Presets and skins in the rules that are not there.
pub fn unknown(rules: &Rules, all: &[&Preset], skins: &[String]) -> Vec<String> {
    let mut lines = Vec::new();
    for (rule, [presets, skins_of, _]) in rules.looks() {
        let line = |what, name: &str| no_such(rule, what, name);
        for name in presets {
            if !all.iter().any(|preset| preset.name == *name) {
                lines.push(line("shape", name));
            }
        }
        for name in skins_of {
            if !lists(skins, name) {
                lines.push(line("skin", name));
            }
        }
    }
    lines
}

/// If a look is only for other bodies than the one that is installed.
pub fn is_foreign(bodies: &[&'static Body], families: &[(bodies::Sex, &str)]) -> bool {
    let mut families = families.iter();
    families.any(|(sex, family)| check::foreign(*sex, bodies.to_vec(), family).is_some())
}

/// Presets, skins and paints that are for another body, going by their names. A guess.
pub fn foreign(
    rules: &Rules,
    all: &[&Preset],
    known: &Paints,
    families: &[(bodies::Sex, &str)],
) -> Vec<String> {
    let mut lines = Vec::new();
    let mut add = |rule: &str, name: &str, bodies: Vec<&'static Body>| {
        for (sex, family) in families {
            if let Some(other) = check::foreign(*sex, bodies.clone(), family) {
                lines.push(format!(
                    "{rule}: \"{name}\" is for {other}, the body is {family}"
                ));
            }
        }
    };
    for preset in all {
        for rule in rules.naming(&preset.name, presets::sex(preset)) {
            add(rule, &preset.name, bodies_of_preset(preset));
        }
    }
    for (rule, [_, skins, paints]) in rules.looks() {
        for skin in skins {
            add(rule, skin, bodies::named_in(skin));
        }
        for (name, parts) in known.iter().filter(|(name, _)| lists(paints, name)) {
            add(rule, name, bodies_of(name, parts));
        }
    }
    lines
}

pub fn save(files: &Files, output: &Path) -> io::Result<()> {
    for (folder, text) in [(OBODY, &files.obody), (OSKIN, &files.oskin)] {
        let folder = output.join(folder);
        fs::create_dir_all(&folder)?;
        // Half a file would stop the game at its start. Both engines only read ".json".
        let half = folder.join("Atrium looks.new");
        fs::write(&half, text)?;
        fs::rename(half, folder.join(OWN))?;
        let _ = fs::remove_file(folder.join(OLD));
    }
    Ok(())
}
