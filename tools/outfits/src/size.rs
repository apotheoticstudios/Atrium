//! How much more or less room a preset gives the body, as one number, and its outline for a plain dummy.
//! The names of presets rarely say that.
use crate::form::{Cuts, Form};
use crate::mesh::{self, Moves, Point, Surface};
use crate::plan::{Build, is_body};
use crate::project::{Project, Set, text};
use crate::xml::tags;
use std::collections::HashMap;
use std::path::Path;
use std::{fs, io};

/// The value of a preset for a slim and for a heavy body.
type Values = [Option<f32>; 2];

struct Slider {
    /// Between a slim and a heavy body, if no preset moves it.
    start: [f32; 2],
    /// 100 is the mesh without this slider.
    turned: bool,
    moves: Moves,
}

impl Slider {
    /// How much of it there is, between somebody slim and somebody heavy.
    fn share(&self, values: [f32; 2]) -> f32 {
        let share = f32::midpoint(values[0], values[1]) / 100.;
        if self.turned { 1. - share } else { share }
    }

    fn shift(&self, points: &mut [Point], share: f32) {
        for (at, far) in self.moves.iter().filter(|_| share != 0.) {
            if let Some(point) = points.get_mut(usize::from(*at)) {
                (0..3).for_each(|i| point[i] += far[i] * share);
            }
        }
    }
}

struct Body {
    /// As it is without a preset.
    surface: Surface,
    cuts: Option<Cuts>,
    sliders: HashMap<String, Slider>,
}

/// What a preset does to the body.
pub struct Size {
    pub name: String,
    /// In percent of the body as it was made.
    pub more: i32,
    /// `None` if a part of the body is missing.
    pub form: Option<Form>,
}

/// For each preset that fits. None are named if there is nothing to choose, or if this cannot read the
/// body.
pub fn sizes(project: &Project, build: &Build) -> io::Result<Vec<Size>> {
    let set = build.sets.iter().find(|set| is_body(set));
    let Some(set) = set.filter(|_| build.presets.len() > 1) else {
        return Ok(Vec::new());
    };
    let Some(body) = Body::read(project, set)? else {
        return Ok(Vec::new());
    };
    let (mut files, mut sizes) = (HashMap::new(), Vec::new());
    for (name, _) in &build.presets {
        // Several bodies can have a preset with this name.
        for preset in project.presets.iter().filter(|p| p.name == *name) {
            if !files.contains_key(&preset.file) {
                files.insert(&preset.file, presets(&preset.file)?);
            }
            let values = files[&preset.file].get(name);
            if let Some((more, form)) = values.and_then(|values| body.with(values)) {
                let name = name.clone();
                sizes.push(Size { name, more, form });
                break;
            }
        }
    }
    Ok(sizes)
}

/// The sliders that each preset in a file moves.
fn presets(file: &Path) -> io::Result<HashMap<String, HashMap<String, Values>>> {
    let mut all = HashMap::new();
    let mut now = None;
    for tag in tags(&text(file)?).filter(|tag| !tag.end) {
        let about = |what| tag.attribute(what).unwrap_or_default();
        if tag.name == "Preset" {
            // If two have this name, BodySlide only sees the first.
            now = Some(about("name")).filter(|name| !all.contains_key(name));
            all.extend(now.clone().map(|name| (name, HashMap::new())));
        } else if let Some(sliders) = now.as_ref().and_then(|name| all.get_mut(name))
            && tag.name == "SetSlider"
            && let Ok(value) = about("value").trim().parse()
        {
            let values: &mut Values = sliders.entry(about("name")).or_default();
            let size = about("size");
            for (at, own) in ["small", "big"].into_iter().enumerate() {
                if size == own || size == "both" {
                    values[at] = Some(value);
                }
            }
        }
    }
    Ok(all)
}

impl Body {
    fn read(project: &Project, set: &Set) -> io::Result<Option<Self>> {
        let source = project.shapes(set).filter(|file| file.is_file());
        let surface = source.map(fs::read).transpose()?;
        let Some(mut surface) = surface.and_then(|file| mesh::surface(&file)) else {
            return Ok(None);
        };
        // The sliders of each shape in the mesh, and the last point that they move.
        let mut shapes: HashMap<String, (u16, HashMap<String, Slider>)> = HashMap::new();
        let mut files = HashMap::new();
        let (mut inside, mut slider) = (false, None);
        for tag in tags(&text(&set.path)?) {
            let about = |what| tag.attribute(what).unwrap_or_default();
            let is = |what| matches!(&*about(what).to_lowercase(), "true" | "1");
            match (tag.name, tag.end) {
                ("SliderSet" | "SliderSetAddOn", end) => {
                    inside = !end && about("name") == set.name;
                }
                ("Slider", false) if inside => {
                    // These leave a part out, or only change the texture.
                    let shapes = !["zap", "uv", "clamp"].into_iter().any(is);
                    let start = set.sliders.iter().find(|own| own.name == about("name"));
                    slider = start.filter(|_| shapes).map(|own| (own, is("invert")));
                }
                ("Data", false) if inside => {
                    let path = tag.text().replace('/', "\\");
                    let (Some((own, turned)), Some((file, name))) =
                        (slider, path.rsplit_once('\\'))
                    else {
                        continue;
                    };
                    if !files.contains_key(file) {
                        let found = project.beside(set, file).map(fs::read).transpose()?;
                        files.insert(file.to_owned(), found.and_then(|f| moves(&f)));
                    }
                    let all = files.get_mut(file).and_then(Option::as_mut);
                    let Some(moves) = all.and_then(|all| all.remove(name)) else {
                        continue;
                    };
                    let shape = shapes.entry(about("target")).or_default();
                    let last = moves.iter().map(|(at, _)| *at).max();
                    shape.0 = shape.0.max(last.unwrap_or(0));
                    let start = own.start;
                    let slider = Slider {
                        start,
                        turned,
                        moves,
                    };
                    shape.1.insert(own.name.clone(), slider);
                }
                _ => (),
            }
        }
        // The body itself has the most points, as in `surface`.
        let Some((_, sliders)) = shapes.into_values().max_by_key(|(last, _)| *last) else {
            return Ok(None);
        };
        for slider in sliders.values() {
            slider.shift(&mut surface.points, slider.share(slider.start));
        }
        Ok(Some(Self {
            cuts: Cuts::of(&surface.points, &surface.triangles),
            surface,
            sliders,
        }))
    }

    /// How much more there is of it, and its form. `None` if the preset is for another body.
    fn with(&self, preset: &HashMap<String, Values>) -> Option<(i32, Option<Form>)> {
        let mut points = self.surface.points.clone();
        let mut is_known = preset.is_empty();
        for (name, [slim, heavy]) in preset {
            let Some(slider) = self.sliders.get(name) else {
                continue;
            };
            is_known = true;
            let [start_slim, start_heavy] = slider.start;
            let values = [slim.unwrap_or(start_slim), heavy.unwrap_or(start_heavy)];
            let share = slider.share(values) - slider.share(slider.start);
            slider.shift(&mut points, share);
        }
        let more = (self.room(&points) / self.room(&self.surface.points) - 1.) * 100.;
        // More than that is from a damaged file.
        let form = || self.cuts.as_ref()?.form(&points);
        (is_known && more < 1000.).then(|| (more.round() as i32, form()))
    }

    /// The body is open at the neck, the hands and the feet. That is the same for all shapes.
    fn room(&self, points: &[Point]) -> f32 {
        let count = points.len() as f32;
        let middle =
            [0, 1, 2].map(|i| self.surface.points.iter().map(|p| p[i]).sum::<f32>() / count);
        let parts = self.surface.triangles.iter().map(|corners| {
            let [a, b, c] = corners.map(|at| {
                let point = points[usize::from(at)];
                [0, 1, 2].map(|i| point[i] - middle[i])
            });
            a[0] * (b[1] * c[2] - b[2] * c[1])
                + a[1] * (b[2] * c[0] - b[0] * c[2])
                + a[2] * (b[0] * c[1] - b[1] * c[0])
        });
        parts.sum::<f32>().abs()
    }
}

/// A file with what sliders do (`.osd`): how far each of them moves which points, by its name there.
fn moves(file: &[u8]) -> Option<HashMap<String, Moves>> {
    let mut rest = file.strip_prefix(b"\0DSO")?;
    let mut take = |count: usize| {
        let (now, after) = rest.split_at_checked(count)?;
        rest = after;
        Some(now)
    };
    take(4)?;
    let count = u32::from_le_bytes(take(4)?.try_into().ok()?);
    let mut all = HashMap::new();
    for _ in 0..count {
        let length = take(1)?[0];
        let name = String::from_utf8_lossy(take(length.into())?).into_owned();
        let count = u16::from_le_bytes(take(2)?.try_into().ok()?);
        let points = take(usize::from(count) * 14)?.as_chunks::<14>().0.iter();
        let points = points.map(|[a, b, far @ ..]| {
            let far = far.as_chunks().0;
            let far = [far[0], far[1], far[2]].map(f32::from_le_bytes);
            (u16::from_le_bytes([*a, *b]), far)
        });
        all.insert(name, points.collect());
    }
    Some(all)
}
