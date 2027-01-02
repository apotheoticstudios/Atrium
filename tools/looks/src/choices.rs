//! What a rule can give, for a page, and to which groups of people.
use crate::catalog::{About, Bodies, Lists};
use crate::files::Files;
use crate::paints::{self, Area};
use crate::rules::{self, Sex, Who, is_fine, look_up, sex};
use crate::special::{Special, race_groups};
use crate::{catalog, check, colours, kinds, presets, skins, write};
use atrium_plugins::{Data, Game};
use serde::Serialize;
use shared::bodies::named_in;
use shared::bodies_of_preset;
use shared::groups::GROUPS;
use shared::project::Preset;
use shared::tags;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io;
use std::path::Path;

/// `fits` is a guess, going by the names. What does not fit can still be named in a rule. `file` is
/// the one in Data that it is from.
#[derive(Serialize)]
struct PresetChoice {
    name: String,
    sex: Sex,
    fits: bool,
    /// How much larger it makes the body, in percent of all of it, or smaller if below zero.
    #[serde(skip_serializing_if = "Option::is_none")]
    size: Option<i32>,
    #[serde(flatten)]
    about: ForPage,
}

/// What is the same for all three.
#[derive(Serialize)]
struct ForPage {
    /// From the largest kind to the smallest, joined with a `/`.
    kind: String,
    /// What decided that.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    by: Vec<&'static str>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    tags: Vec<&'static str>,
    /// The race, the group or the person who gets it, and nobody else by chance.
    #[serde(skip_serializing_if = "Option::is_none")]
    made_for: Option<String>,
    /// Why nobody gets it by chance, and a page does not need to show it.
    #[serde(skip_serializing_if = "Option::is_none")]
    out: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    file: Option<String>,
}

impl From<About> for ForPage {
    fn from(about: About) -> Self {
        Self {
            kind: about.kind.join("/"),
            by: about.by,
            tags: about.tags,
            file: about.file,
            made_for: about.made_for.map(|made| made.name),
            out: about.out,
        }
    }
}

#[derive(Serialize)]
struct SkinChoice {
    name: String,
    sexes: Vec<Sex>,
    fits: bool,
    /// The name is that of a mod.
    #[serde(rename = "mod", skip_serializing_if = "Option::is_none")]
    of_mod: Option<String>,
    /// What everybody wears without us.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    now: bool,
    /// About how it looks in the game, like `#e2b59e`.
    #[serde(skip_serializing_if = "Option::is_none")]
    colour: Option<String>,
    /// Of all its files. Nothing if that is less than one.
    #[serde(skip_serializing_if = "Option::is_none")]
    megabytes: Option<u64>,
    #[serde(flatten)]
    about: ForPage,
}

#[derive(Serialize)]
struct PaintChoice {
    name: String,
    /// The name without the marks of its pack, if that is another one.
    #[serde(skip_serializing_if = "Option::is_none")]
    label: Option<String>,
    sexes: Vec<Sex>,
    /// What says for whom it is.
    #[serde(skip_serializing_if = "Option::is_none")]
    sexes_by: Option<&'static str>,
    fits: bool,
    places: BTreeSet<Area>,
    /// For its picture, if it can have one.
    #[serde(skip_serializing_if = "Option::is_none")]
    texture: Option<String>,
    #[serde(flatten)]
    about: ForPage,
}

/// In the order in which their rules should stand, as in the clothing tool.
#[derive(Serialize)]
struct Group {
    name: &'static str,
    npcs: usize,
    /// Of these. Not those for whom the game picks the sex too.
    women: usize,
    men: usize,
    /// It is about a race. Its people can be in one of the others too, which come first.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    is_race: bool,
}

#[derive(Serialize)]
pub struct Choices {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    groups: Vec<Group>,
    presets: Vec<PresetChoice>,
    skins: Vec<SkinChoice>,
    paints: Vec<PaintChoice>,
    /// Why nobody gets a paint in this game, whatever the rules say.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub no_paints: Option<&'static str>,
    kinds: Kinds,
}

/// What a page needs to sort them, and to say what something is instead.
#[derive(Serialize)]
struct Kinds {
    presets: Vec<String>,
    skins: Vec<String>,
    paints: Vec<String>,
    /// Of each part of these, and of the tags.
    names: BTreeMap<String, String>,
    /// For whom something can be made, apart from single people.
    made_for: Vec<String>,
    /// What people can be, as in NPC clothing.
    tags: tags::Names,
    /// Who has paints of some kinds most often, if nothing else says for whom one is.
    usual: BTreeMap<&'static str, Sex>,
}

fn kinds(special: &Special) -> Kinds {
    let [presets, skins, paints] = kinds::all();
    let all = [&presets, &skins, &paints].into_iter().flatten();
    let parts = all.flat_map(|kind| kind.split('/')).chain(kinds::SIZES);
    Kinds {
        names: parts
            .map(|part| (part.into(), kinds::name_of(part)))
            .collect(),
        made_for: special.groups().map(|group| group.name).collect(),
        tags: tags::names(),
        usual: kinds::USUAL.into(),
        presets,
        skins,
        paints,
    }
}

/// Who is in each group, in the order in which their rules should stand, and then who is of each race.
pub fn who_is_in(game: &Game, data: &Data) -> io::Result<[Vec<(&'static str, Who)>; 2]> {
    let named = |name: &'static str| {
        let groups = vec![name.into()];
        let who = Who {
            groups,
            ..Who::default()
        };
        (name, who)
    };
    let groups = GROUPS.iter().map(|(name, _)| named(name));
    let mut all = [
        groups.collect::<Vec<_>>(),
        race_groups().map(named).collect(),
    ];
    let who = all.iter_mut().flatten().map(|(_, who)| who);
    look_up(who, game, data, &HashMap::new())?;
    Ok(all)
}

fn groups(data: &Data, game: &Game) -> io::Result<Vec<Group>> {
    let [groups, races] = who_is_in(game, data)?;
    let mut people = rules::people(game);
    let group = |name, is_race, sexes: Vec<_>| {
        let of = |sex| sexes.iter().filter(|of| **of == Some(sex)).count();
        Group {
            name,
            npcs: sexes.len(),
            women: of(Sex::Female),
            men: of(Sex::Male),
            is_race,
        }
    };
    let races = races.iter().map(|(name, who)| {
        let fits = people.iter().filter(|npc| who.fits(game, npc));
        group(name, true, fits.map(|npc| sex(game, npc)).collect())
    });
    let races: Vec<_> = races.collect();
    let groups = groups.iter().map(|(name, who)| {
        // An innkeeper is also one of the townspeople, but only the first group counts.
        let fits = people.extract_if(.., |npc| who.fits(game, npc));
        group(name, false, fits.map(|npc| sex(game, npc)).collect())
    });
    Ok(groups.chain(races).collect())
}

/// Without the list of plugins it has no groups.
pub fn choices(data: &Data, plugins: Option<&Path>, lists: Lists) -> io::Result<Choices> {
    let files = Files::read(data)?;
    let game = plugins.map(|plugins| Game::read_everything(data, plugins));
    let game = game.transpose()?;
    let special = game.as_ref().map(Special::read).unwrap_or_default();
    let project = check::bodyslide(data)?;
    let report = check::check(&files, &project, &[])?;
    // The body of the game cannot change its shape.
    let changes = |sex| {
        !report
            .of_game
            .iter()
            .any(|of_game| Sex::from(*of_game) == sex)
    };
    let fits = |preset: &Preset| {
        changes(presets::sex(preset))
            && !write::is_foreign(&bodies_of_preset(preset), &report.families)
    };
    let mut all = presets::of_obody(&project);
    presets::one_each(&mut all, |preset| !fits(preset));
    let about = catalog::shapes(data, &Bodies::read(&files, &project)?, &all, &special);
    let presets = all.iter().zip(about).map(|(preset, about)| {
        let fits = fits(preset);
        PresetChoice {
            name: preset.name.clone(),
            sex: presets::sex(preset),
            fits,
            size: about.size.filter(|_| fits),
            about: about.into(),
        }
    });
    let mut presets: Vec<_> = presets.collect();
    presets.sort_by_cached_key(|preset| (preset.name.clone(), preset.sex as u8));
    let skins = skins::read(&files, &report.packs, lists.skins)?.into_iter();
    let skins: Vec<_> = skins.filter(|skin| is_fine(&skin.name)).collect();
    let colours = colours::of_skins(&files, &skins);
    let paints = paints::find(&files)?;
    let about = catalog::paints(&files, &paints, &special, &catalog::mods_of(lists.mods)?)?;
    let labels = kinds::labels(&paints);
    Ok(Choices {
        no_paints: None,
        kinds: kinds(&special),
        groups: game.map_or(Ok(Vec::new()), |game| groups(data, &game))?,
        presets,
        skins: skins
            .into_iter()
            .zip(colours)
            .map(|(skin, colour)| SkinChoice {
                sexes: skin.sexes(),
                fits: !write::is_foreign(&named_in(&skin.name), &report.families),
                of_mod: skin.of_mod.as_ref().map(|_| skin.name.clone()),
                now: skin.sexes().into_iter().all(|sex| skin.is_now(sex)),
                about: catalog::skin(&files, &skin, colour.as_deref(), &special).into(),
                megabytes: Some(skins::size(&skin.files(&files)) / 1_000_000).filter(|mb| *mb > 0),
                name: skin.name,
                colour,
            })
            .collect(),
        paints: paints
            .iter()
            .zip(about.into_iter().zip(labels))
            .map(|((name, parts), (about, label))| PaintChoice {
                sexes: about.sexes.clone(),
                sexes_by: about.sexes_by,
                fits: !write::is_foreign(&paints::bodies_of(name, parts), &report.families),
                texture: paints::texture_of(parts),
                name: name.clone(),
                label: Some(label).filter(|label| label != name),
                places: parts.iter().map(|(area, _)| *area).collect(),
                about: about.into(),
            })
            .collect(),
    })
}
