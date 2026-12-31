//! What a preset of BodySlide does to a body in the game.
//!
//! BodySlide has built the mesh with the usual values of the sliders, and the game adds morphs to
//! that mesh. So a morph is the value of the preset without the usual one.
use crate::check::place;
use crate::rules::Sex;
use atrium_plugins::Data;
use shared::project::{Preset, Project, Set};
use shared::xml::{Tag, tags};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::{fs, io};

/// Its share for a slim and for a heavy body.
#[derive(Clone, Debug, PartialEq)]
pub struct Slider {
    pub name: String,
    pub slim: f32,
    pub heavy: f32,
    /// The body itself uses it for the difference between slim and heavy, often where it meets the head, the
    /// hands and the feet. So it has to go by the real weight.
    pub by_weight: bool,
}

#[derive(Clone, Copy, Default)]
struct Usual {
    slim: f32,
    heavy: f32,
    /// 100 is the mesh without this slider.
    turned: bool,
    /// Hides a part, or only cuts off. The game cannot do that.
    not_in_game: bool,
}

impl Usual {
    fn is_by_weight(&self) -> bool {
        self.slim != self.heavy
    }
}

/// The sliders of the installed body.
pub struct Body {
    usual: HashMap<String, Usual>,
    /// The mesh that BodySlide starts from. Several if nobody can tell which body it is.
    pub starts: Vec<PathBuf>,
}

/// Of each slider, for somebody slim and somebody heavy.
pub type Values = Vec<(String, [Option<f32>; 2])>;

impl Body {
    pub fn read(project: &Project, sex: Sex) -> io::Result<Self> {
        let mesh = match sex {
            Sex::Female => "\\femalebody",
            Sex::Male => "\\malebody",
        };
        let sets = project.sets.iter().filter(|s| s.key().ends_with(mesh));
        let mut sets: Vec<&Set> = sets.collect();
        if let Some(set) = project.installed(&sets) {
            sets = vec![set];
        }
        // The same slider mostly has the same usual value in all bodies.
        let mut all = HashMap::new();
        for file in files(&project.folder.join("SliderSets"))? {
            let stem = file.file_stem().unwrap_or_default().to_string_lossy();
            if !sets.iter().any(|set| set.file == stem) {
                continue;
            }
            let mut inside = None;
            for tag in tags(&String::from_utf8_lossy(&fs::read(&file)?)) {
                match (tag.name, tag.end) {
                    ("SliderSet" | "SliderSetAddOn", end) => {
                        let name = tag.attribute("name").filter(|_| !end);
                        inside = sets.iter().find(|set| Some(&set.name) == name.as_ref());
                    }
                    ("Slider", false) => {
                        if let (Some(set), Some(name)) = (inside, tag.attribute("name")) {
                            all.entry(name).or_insert_with(|| usual(&tag, set.weights));
                        }
                    }
                    _ => (),
                }
            }
        }
        Ok(Self {
            usual: all,
            starts: sets.iter().filter_map(|set| project.shapes(set)).collect(),
        })
    }

    /// Only the sliders that change something.
    pub fn sliders(&self, data: &Data, preset: &Preset) -> io::Result<Vec<Slider>> {
        Ok(self.changes(values(data, preset)?))
    }

    /// How far BodySlide moves the mesh that it starts from, with these values and the usual ones for the rest.
    pub fn built(&self, values: &Values) -> Vec<Slider> {
        let all = self.usual.iter().filter(|(_, usual)| !usual.not_in_game);
        let all = all.map(|(name, usual)| {
            let own = values.iter().find(|(known, _)| known == name);
            let [slim, heavy] = own.map_or([None; 2], |(_, own)| *own);
            let share = |value: Option<f32>, usual_value: f32| {
                let share = value.unwrap_or(usual_value) / 100.0;
                if usual.turned { 1.0 - share } else { share }
            };
            Slider {
                name: name.clone(),
                slim: share(slim, usual.slim),
                heavy: share(heavy, usual.heavy),
                by_weight: usual.is_by_weight(),
            }
        });
        all.collect()
    }

    pub fn changes(&self, values: Values) -> Vec<Slider> {
        let sliders = values.into_iter().filter_map(|(name, [slim, heavy])| {
            let usual = self.usual.get(&name).copied().unwrap_or_default();
            let share = |value: Option<f32>, usual_value: f32| {
                let more = (value.unwrap_or(usual_value) - usual_value) / 100.0;
                if usual.turned { -more } else { more }
            };
            let slider = Slider {
                slim: share(slim, usual.slim),
                heavy: share(heavy, usual.heavy),
                by_weight: usual.is_by_weight(),
                name,
            };
            let changes = slider.slim.abs().max(slider.heavy.abs()) >= 0.001;
            let plain = !slider.name.contains(char::is_control) && !slider.name.is_empty();
            (changes && plain && !usual.not_in_game).then_some(slider)
        });
        sliders.collect()
    }
}

/// The sliders of a preset with their values as BodySlide shows them, for somebody slim and somebody heavy.
// shortcut: reads the whole file for each preset, until packs have many hundreds in one file. 300 in
// one took 2 seconds for `choices`.
pub fn values(data: &Data, preset: &Preset) -> io::Result<Values> {
    let text = fs::read(place(data, &preset.file).as_ref().unwrap_or(&preset.file))?;
    let mut values = Values::new();
    let mut inside = false;
    for tag in tags(&String::from_utf8_lossy(&text)) {
        if tag.name == "Preset" {
            // A second one with this name would not count.
            if inside {
                break;
            }
            inside = !tag.end && tag.attribute("name").as_ref() == Some(&preset.name);
        }
        if !inside || tag.name != "SetSlider" || tag.end {
            continue;
        }
        let (Some(name), Some(value)) = (tag.attribute("name"), number(&tag, "value")) else {
            continue;
        };
        let at = values.iter().position(|(known, _)| *known == name);
        let at = at.unwrap_or_else(|| {
            values.push((name, [None; 2]));
            values.len() - 1
        });
        let size = tag.attribute("size").unwrap_or_default();
        for (end, word) in ["small", "big"].into_iter().enumerate() {
            if size == word || size == "both" {
                values[at].1[end] = Some(value);
            }
        }
    }
    Ok(values)
}

fn usual(tag: &Tag, weights: bool) -> Usual {
    let is = |key| {
        let value = tag.attribute(key).unwrap_or_default().to_lowercase();
        value.starts_with("true")
    };
    let [slim, heavy] = if weights {
        ["small", "big"]
    } else {
        ["default", "default"]
    };
    Usual {
        slim: number(tag, slim).unwrap_or_default(),
        heavy: number(tag, heavy).unwrap_or_default(),
        turned: is("invert"),
        not_in_game: is("zap") || is("clamp"),
    }
}

fn number(tag: &Tag, key: &str) -> Option<f32> {
    let number: f32 = tag.attribute(key)?.trim().parse().ok()?;
    number.is_finite().then_some(number)
}

fn files(folder: &Path) -> io::Result<Vec<PathBuf>> {
    let mut all = Vec::new();
    let entries = match fs::read_dir(folder) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(all),
        entries => entries?,
    };
    for entry in entries {
        let path = entry?.path();
        if path.is_dir() {
            all.extend(files(&path)?);
        } else {
            all.push(path);
        }
    }
    all.sort();
    Ok(all)
}
