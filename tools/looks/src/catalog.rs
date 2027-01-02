//! What is known about each shape, skin and tattoo: its kind, for whom it was made, and why somebody
//! should not have it at all. `choices` shows it, and `write` gives by chance only what is for everyone.
use crate::drawn::{self, Drawn};
use crate::files::{Files, is_texture};
use crate::kinds::{self, Kind, Said, Told};
use crate::paints::{self, Paints};
use crate::rules::{OwnTags, Sex, in_parallel};
use crate::skins::Skin;
use crate::special::{MadeFor, Special};
use crate::{nif, presets, shapes, size};
use atrium_plugins::Data;
use shared::project::{Preset, Project};
use std::collections::HashMap;
use std::path::Path;
use std::{fs, io};

/// What Atrium knows about the mods, and the Data folder does not. Each is a file with a line for each file.
#[derive(Clone, Copy, Default)]
pub struct Lists<'a> {
    /// The skins of single mods.
    pub skins: Option<&'a Path>,
    /// Which mod a file is from.
    pub mods: Option<&'a Path>,
}

#[derive(Default)]
pub struct About {
    pub kind: Kind,
    /// What decided the kind. Nothing if nothing did.
    pub by: Vec<&'static str>,
    pub sexes: Vec<Sex>,
    /// What says that, for a paint. A shape and a skin are made for one body.
    pub sexes_by: Option<&'static str>,
    pub is_paint: bool,
    /// What else can be asked for, beside the kind.
    pub tags: Vec<&'static str>,
    /// Only for these, and nobody else gets it by chance.
    pub made_for: Option<MadeFor>,
    /// Why it is nothing that somebody should have. A rule that names it still gives it.
    pub out: Option<&'static str>,
    /// Of a shape: how much larger it makes the body, in percent of all of it, or smaller if below zero.
    pub size: Option<i32>,
    /// The file of Data that it is from, to know its mod.
    pub file: Option<String>,
}

impl About {
    /// `of` is a kind, or only parts of one in their order: `tattoos/dragons` are those on all places, and
    /// `curvy/large` are the large ones of these.
    pub fn is(&self, of: &str) -> bool {
        let mut kind = self.kind.iter();
        let mut parts = of.split('/');
        parts.all(|part| self.tags.contains(&part) || kind.any(|own| *own == part))
    }

    /// The user always knows better.
    pub fn correct(&mut self, own: &OwnTags, special: &Special) {
        if let Some(kind) = own.kind.as_deref().and_then(kinds::known) {
            self.kind = kind;
            if [None, Some(kinds::ITS_TYPE)].contains(&self.sexes_by) && self.is_paint {
                let usual = kinds::usual_sex(&self.kind);
                self.sexes = usual.map_or(vec![Sex::Female, Sex::Male], |sex| vec![sex]);
                self.sexes_by = usual.map(|_| kinds::ITS_TYPE);
            }
            // Whoever says what it is wants to have it. A mesh for creatures still fits nobody.
            self.out = self.out.filter(|out| *out == kinds::CREATURES);
        }
        match own.made_for.as_deref() {
            Some("") => self.made_for = None,
            Some(name) => {
                if let Some(made_for) = special.called(name) {
                    self.made_for = Some(made_for);
                }
            }
            None => (),
        }
        if let Some(whom) = own.sex.filter(|_| self.is_paint) {
            self.sexes = whom.sexes();
            self.sexes_by = Some("your choice");
        }
    }
}

/// The body of women and that of men: its sliders, and its mesh.
pub struct Bodies([(shapes::Body, Option<size::Body>); 2]);

impl Bodies {
    pub fn read(files: &Files, project: &Project) -> io::Result<Self> {
        let read = |sex| -> io::Result<_> {
            let usual = shapes::Body::read(project, sex)?;
            let mut body = size::Body::read(files, sex)?;
            // As in the pictures and in Outfit builder: a shape that is built in counts for nothing.
            if let (Some(body), [start]) = (&mut body, &usual.starts[..]) {
                body.without_shape(start, &usual.built(&Vec::new()));
            }
            Ok((usual, body))
        };
        Ok(Self([read(Sex::Female)?, read(Sex::Male)?]))
    }

    /// Whether it was built with a shape in it. The game adds all others to that. As its maker left it is
    /// right, and so is each preset for a body without a shape, which can move a slider for that.
    pub fn has_shape(&self, data: &Data, sex: Sex, all: &[&Preset]) -> bool {
        let (usual, Some(body)) = &self.0[sex as usize] else {
            return false;
        };
        let plain = all.iter().filter(|preset| presets::sex(preset) == sex);
        let plain = plain.filter(|preset| presets::is_plain(preset));
        let plain = plain.filter_map(|preset| shapes::values(data, preset).ok());
        let plain = plain.chain([Vec::new()]);
        let built: Vec<_> = plain.map(|values| usual.built(&values)).collect();
        let starts = usual.starts.iter().filter_map(|file| {
            let start = nif::surface(&fs::read(file).ok()?)?;
            body.has_shape(&start.points, &built)
        });
        let starts: Vec<_> = starts.collect();
        !starts.is_empty() && starts.into_iter().all(|has_shape| has_shape)
    }
}

/// In the order of `all`.
pub fn shapes(data: &Data, bodies: &Bodies, all: &[&Preset], special: &Special) -> Vec<About> {
    let about = |preset: &&Preset| {
        let (usual, body) = &bodies.0[presets::sex(preset) as usize];
        let values = shapes::values(data, preset).ok();
        let shown = values
            .iter()
            .flatten()
            .filter_map(|(name, [slim, heavy])| Some((name.clone(), heavy.or(*slim)?)));
        let shown: Vec<_> = shown.collect();
        let sliders = values.map(|values| usual.changes(values));
        let changes = sliders.as_ref().is_none_or(|sliders| !sliders.is_empty());
        let file = preset.file.file_stem().unwrap_or_default();
        let file = file.to_string_lossy();
        let names = [&*preset.name, &file];
        // OBody NG looks for more words, but only in the name.
        const CLOTHES: &str = "outfit, clothed, padded, clvg, cleavage";
        let is_for_clothes = names.iter().any(|name| Said::by(name).any(CLOTHES));
        let built = body.as_ref().zip(sliders);
        let build = built.as_ref().and_then(|(body, all)| body.more(all));
        let Told { kind, by } = kinds::of_shape(&preset.name, &file, &shown, build);
        About {
            kind,
            by,
            sexes: vec![presets::sex(preset)],
            tags: build.iter().map(|build| build.size()).collect(),
            file: preset.file.file_name().map(|name| {
                let folder = "CalienteTools/BodySlide/SliderPresets";
                format!("{folder}/{}", name.to_string_lossy())
            }),
            made_for: special.made_for(&names, false),
            out: kinds::is_no_look(&preset.name)
                .or((presets::is_plain(preset) || !changes).then_some("has no shape"))
                .or(is_for_clothes.then_some("is for clothes")),
            size: build.map(|build| build.size),
            ..About::default()
        }
    };
    in_parallel(all, about)
}

const DAMAGED: &str = "has a damaged file";

/// In the order of `all`. `colour` is like `#e2b59e`.
pub fn skin(files: &Files, skin: &Skin, colour: Option<&str>, special: &Special) -> About {
    let (kind, by) = match (skin.whose(), colour.and_then(kinds::of_colour)) {
        ("people", Some(kind)) => (kind, Some("its colour")),
        ("people", None) => (kinds::OTHER, None),
        (others, _) => (others, Some("its files")),
    };
    About {
        kind: vec![kind],
        by: by.into_iter().collect(),
        sexes: skin.sexes(),
        file: home_of(files, skin).filter(|_| skin.of_mod.is_none()),
        made_for: special.made_for(&[&skin.name], false),
        out: kinds::is_no_look(&skin.name).or_else(|| {
            let mut all = skin.files(files).into_iter();
            all.any(|file| !is_texture(&file)).then_some(DAMAGED)
        }),
        ..About::default()
    }
}

/// In the order of `all`. `mods` are the names of the mods by their files, as `mods_of` reads them.
pub fn paints(
    files: &Files,
    all: &Paints,
    special: &Special,
    mods: &HashMap<String, String>,
) -> io::Result<Vec<About>> {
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
        let home = files.home(texture);
        let archive = home.as_deref().filter(|home| !home.ends_with(".dds"));
        let archive = archive.unwrap_or("");
        let of_mod = home.as_ref().and_then(|home| mods.get(&key(home)));
        let of_mod = of_mod.map_or("", |name| name);
        let Told { kind, by } = kinds::of_paint(name, parts, archive, of_mod, seen);
        let of_mod = [of_mod, kinds::file_of(archive)];
        let (sexes, sexes_by) = paints::sexes_of(name, parts, &of_mod, &kind);
        About {
            kind,
            by,
            sexes,
            sexes_by,
            is_paint: true,
            file: home,
            made_for: special.made_for(&[name, file], true),
            out: is_empty
                .then_some("has nothing on it")
                .or_else(|| kinds::is_no_paint(name, texture))
                .or_else(|| {
                    let of_set = all.is_in_set(name);
                    of_set.then_some("is a part of a set")
                })
                .or_else(|| {
                    // What could be drawn is fine.
                    let mut all = parts.iter().filter(|_| drawn.is_none());
                    let is_damaged = all.any(|(_, path)| {
                        let file = files.data.find(path);
                        file.is_some_and(|file| !is_texture(&file))
                    });
                    is_damaged.then_some(DAMAGED)
                }),
            ..About::default()
        }
    };
    Ok(all.iter().map(about).collect())
}

fn key(path: &str) -> String {
    path.to_lowercase().replace('\\', "/")
}

/// A line for each file: its path in Data, a tab, and what its mod is called. Nothing without a list.
pub fn mods_of(list: Option<&Path>) -> io::Result<HashMap<String, String>> {
    let list = list.map_or(Ok(String::new()), fs::read_to_string)?;
    let lines = list.lines().filter_map(|line| line.split_once('\t'));
    Ok(lines.map(|(file, name)| (key(file), name.into())).collect())
}

/// Only if all of it is in one folder. A mix is from several mods.
fn home_of(files: &Files, skin: &Skin) -> Option<String> {
    let folder = |path: &str| path.split('\\').take(3).collect::<Vec<_>>().join("\\");
    let mut paths = skin.textures.values();
    let first = paths.next()?;
    let is_one = paths.all(|path| folder(path) == folder(first));
    is_one.then(|| files.home(first)).flatten()
}
