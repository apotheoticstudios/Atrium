//! What is known about each shape, skin and tattoo: its kind, for whom it was made, and why somebody
//! should not have it at all. `choices` shows it, and `write` gives by chance only what is for everyone.
use crate::drawn::{self, Drawn};
use crate::files::Files;
use crate::kinds::{self, Kind, Said};
use crate::paints::Paints;
use crate::rules::{Sex, in_parallel};
use crate::skins::Skin;
use crate::special::{MadeFor, Special};
use crate::{presets, shapes, size};
use shared::project::{Preset, Project};
use std::io;

#[derive(Default)]
pub struct About {
    pub kind: Kind,
    /// Only for these, and nobody else gets it by chance.
    pub made_for: Option<MadeFor>,
    /// Why it is nothing that somebody should have. A rule that names it still gives it.
    pub out: Option<&'static str>,
    /// Of a shape: how much larger it makes the body, in percent of all of it, or smaller if below zero.
    pub size: Option<i32>,
}

/// In the order of `all`.
pub fn shapes(
    files: &Files,
    project: &Project,
    all: &[&Preset],
    special: &Special,
) -> io::Result<Vec<About>> {
    let mut bodies = Vec::new();
    for sex in [Sex::Female, Sex::Male] {
        bodies.push((
            shapes::Body::read(project, sex)?,
            size::Body::read(files, sex)?,
        ));
    }
    let about = |preset: &&Preset| {
        let (usual, body) = &bodies[presets::sex(preset) as usize];
        let sliders = usual.sliders(preset).ok();
        let changes = sliders.as_ref().is_none_or(|sliders| !sliders.is_empty());
        let file = preset.file.file_stem().unwrap_or_default();
        let names = [&*preset.name, &file.to_string_lossy()];
        // OBody NG looks for more words, but only in the name.
        const CLOTHES: &str = "outfit, clothed, padded, clvg, cleavage";
        let is_for_clothes = names.iter().any(|name| Said::by(name).any(CLOTHES));
        let build = body.as_ref().zip(sliders);
        let build = build.and_then(|(body, sliders)| body.more(&sliders));
        About {
            kind: kinds::of_shape(&preset.name, build),
            made_for: special.made_for(&names, false),
            out: kinds::is_no_look(&preset.name)
                .or((presets::is_plain(preset) || !changes).then_some("has no shape"))
                .or(is_for_clothes.then_some("is for clothes")),
            size: build.map(|build| build.size),
        }
    };
    Ok(in_parallel(all, about))
}

/// In the order of `all`. `colour` is like `#e2b59e`.
pub fn skin(skin: &Skin, colour: Option<&str>, special: &Special) -> About {
    let kind = match skin.whose() {
        "People" => colour.and_then(kinds::of_colour).unwrap_or(kinds::OTHER),
        others => others,
    };
    About {
        kind: vec![kind],
        made_for: special.made_for(&[&skin.name], false),
        out: kinds::is_no_look(&skin.name),
        size: None,
    }
}

/// In the order of `all`.
pub fn paints(files: &Files, all: &Paints, special: &Special) -> io::Result<Vec<About>> {
    let drawn = drawn::of_paints(files, all)?;
    let about = |(name, parts): (&String, &Vec<_>)| {
        let drawn = drawn.get(name).copied();
        let seen = match drawn {
            Some(Drawn::On(place)) => place,
            _ => None,
        };
        let texture = parts.first().map_or("", |(_, path): &(_, String)| path);
        let file = kinds::file_of(texture);
        let is_empty = drawn == Some(Drawn::Empty);
        About {
            kind: kinds::of_paint(name, parts, seen),
            made_for: special.made_for(&[name, file], true),
            out: is_empty
                .then_some("has nothing on it")
                .or_else(|| kinds::is_no_paint(name, texture))
                .or_else(|| {
                    let of_set = all.is_in_set(name);
                    of_set.then_some("is a part of a set")
                }),
            size: None,
        }
    };
    Ok(all.iter().map(about).collect())
}
