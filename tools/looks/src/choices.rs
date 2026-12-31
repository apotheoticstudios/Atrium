//! What a rule can give, for a page, and to which groups of people.
use crate::files::Files;
use crate::paints::{self, Area};
use crate::rules::{Sex, Who, in_parallel, is_fine, is_person, look_up, sex};
use crate::skins::Skin;
use crate::{check, colours, presets, shapes, size, skins, write};
use atrium_plugins::{Data, Game};
use serde::Serialize;
use shared::bodies::named_in;
use shared::bodies_of_preset;
use shared::groups::GROUPS;
use shared::project::{Preset, Project};
use std::collections::BTreeSet;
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
    /// It has no shape, so nobody gets it by chance.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    plain: bool,
    file: Option<String>,
}

#[derive(Serialize)]
struct SkinChoice {
    name: String,
    sexes: Vec<Sex>,
    fits: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    file: Option<String>,
    /// The name is that of a mod.
    #[serde(rename = "mod", skip_serializing_if = "Option::is_none")]
    of_mod: Option<String>,
    /// What everybody wears without us.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    now: bool,
    /// About how it looks in the game, like `#e2b59e`.
    #[serde(skip_serializing_if = "Option::is_none")]
    colour: Option<String>,
}

#[derive(Serialize)]
struct PaintChoice {
    name: String,
    sexes: Vec<Sex>,
    fits: bool,
    places: BTreeSet<Area>,
    file: Option<String>,
    /// For its picture, if it can have one.
    #[serde(skip_serializing_if = "Option::is_none")]
    texture: Option<String>,
}

/// In the order in which their rules should stand, as in the clothing tool.
#[derive(Serialize)]
struct Group {
    name: &'static str,
    npcs: usize,
    /// Of these. Not those for whom the game picks the sex too.
    women: usize,
    men: usize,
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
}

/// Who is in each group, in the order in which their rules should stand.
pub fn who_is_in(game: &Game, data: &Data) -> io::Result<Vec<(&'static str, Who)>> {
    let mut all = GROUPS.map(|(name, _)| Who {
        groups: vec![name.into()],
        ..Who::default()
    });
    look_up(all.iter_mut(), game, data)?;
    let names = GROUPS.iter().map(|(name, _)| *name);
    Ok(names.zip(all).collect())
}

fn groups(data: &Data, plugins: &Path) -> io::Result<Vec<Group>> {
    let game = Game::read_everything(data, plugins)?;
    let all = who_is_in(&game, data)?;
    let mut people: Vec<_> = game.adults().filter(|npc| is_person(&game, npc)).collect();
    let all = all.iter().map(|(name, who)| {
        // An innkeeper is also one of the townspeople, but only the first group counts.
        let fits = people.extract_if(.., |npc| who.fits(&game, npc));
        let sexes: Vec<_> = fits.map(|npc| sex(&game, npc)).collect();
        let of = |sex| sexes.iter().filter(|of| **of == Some(sex)).count();
        Group {
            name,
            npcs: sexes.len(),
            women: of(Sex::Female),
            men: of(Sex::Male),
        }
    });
    Ok(all.collect())
}

/// Without the list of plugins it has no groups. `mods` names the skins of single mods.
pub fn choices(data: &Data, plugins: Option<&Path>, mods: Option<&Path>) -> io::Result<Choices> {
    let files = Files::read(data)?;
    let project = Project::read(&check::bodyslide(data))?;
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
    let mut bodies = Vec::new();
    for sex in [Sex::Female, Sex::Male] {
        let body = size::Body::read(&files, sex)?;
        bodies.push((shapes::Body::read(&project, sex)?, body));
    }
    let size = |preset: &Preset| -> Option<i32> {
        let (usual, body) = &bodies[presets::sex(preset) as usize];
        body.as_ref()?.more(&usual.sliders(preset).ok()?)
    };
    let all = presets::of_obody(&project);
    let mut presets: Vec<_> = in_parallel(&all, |preset| {
        let fits = fits(preset);
        PresetChoice {
            name: preset.name.clone(),
            sex: presets::sex(preset),
            fits,
            size: fits.then(|| size(preset)).flatten(),
            plain: presets::is_plain(preset),
            file: preset.file.file_name().map(|name| {
                let folder = "CalienteTools/BodySlide/SliderPresets";
                format!("{folder}/{}", name.to_string_lossy())
            }),
        }
    });
    presets.sort_by_cached_key(|preset| (preset.name.clone(), preset.sex as u8));
    presets.dedup_by(|a, b| a.name == b.name && a.sex == b.sex);
    let skins = skins::read(&files, &report.packs, mods)?.into_iter();
    let skins: Vec<_> = skins.filter(|skin| is_fine(&skin.name)).collect();
    let colours = colours::of_skins(&files, &skins);
    Ok(Choices {
        no_paints: None,
        groups: plugins.map_or(Ok(Vec::new()), |plugins| groups(data, plugins))?,
        presets,
        skins: skins
            .into_iter()
            .zip(colours)
            .map(|(skin, colour)| SkinChoice {
                sexes: skin.sexes(),
                fits: !write::is_foreign(&named_in(&skin.name), &report.families),
                file: skin
                    .of_mod
                    .is_none()
                    .then(|| home_of(&files, &skin))
                    .flatten(),
                of_mod: skin.of_mod.as_ref().map(|_| skin.name.clone()),
                now: skin.sexes().into_iter().all(|sex| skin.is_now(sex)),
                name: skin.name,
                colour,
            })
            .collect(),
        paints: paints::find(&files)?
            .into_iter()
            .map(|(name, parts)| PaintChoice {
                sexes: paints::sexes_of(&name, &parts),
                fits: !write::is_foreign(&paints::bodies_of(&name, &parts), &report.families),
                file: files.home(&parts[0].1),
                texture: paints::texture_of(&name, &parts),
                name,
                places: parts.into_iter().map(|(area, _)| area).collect(),
            })
            .collect(),
    })
}

/// Only if all of it is in one folder. A mix is from several mods.
fn home_of(files: &Files, skin: &Skin) -> Option<String> {
    let folder = |path: &str| path.split('\\').take(3).collect::<Vec<_>>().join("\\");
    let mut paths = skin.textures.values();
    let first = paths.next()?;
    let is_one = paths.all(|path| folder(path) == folder(first));
    is_one.then(|| files.home(first)).flatten()
}
