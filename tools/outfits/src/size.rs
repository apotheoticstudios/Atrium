//! How much more or less room a preset gives the body, as one number, and what it looks like. The names of presets
//! rarely say that.
use crate::bodies::Sex;
use crate::figure::{self, Figure};
use crate::form::{Cuts, Form};
use crate::mesh::{self, Moves, Point, Surface};
use crate::plan::{Build, is_body};
use crate::project::{self, Preset, Project, Set, in_parallel, text};
use crate::xml::tags;
use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::sync::Arc;
use std::{fs, io, slice};

/// The value of a preset for a slim and for a heavy body.
pub type Values = [Option<f32>; 2];

pub struct Slider {
    /// Between a slim and a heavy body, if no preset moves it.
    start: [f32; 2],
    /// 100 is the mesh without this slider.
    turned: bool,
    pub kind: Kind,
    pub moves: Arc<Moves>,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Shape,
    /// It moves the texture, not the points.
    Texture,
    /// It cuts these points off instead of moving them. And whether the user chose that.
    Cut(Option<bool>),
}

/// The sliders of a set, by their names. In its order, so that all is rounded as BodySlide does it.
pub type Sliders = Vec<(String, Slider)>;

impl Slider {
    /// The same one for something else.
    pub fn with(&self, moves: Moves) -> Self {
        Self {
            moves: Arc::new(moves),
            ..*self
        }
    }

    /// How much of it there is, between somebody slim and somebody heavy.
    fn share(&self, values: [f32; 2]) -> f32 {
        let share = f32::midpoint(values[0], values[1]) / 100.;
        if self.turned { 1. - share } else { share }
    }

    /// How much of it a slim body has, or a heavy one if `heavy` is 1.
    pub fn on(&self, heavy: usize, values: Option<&Values>) -> f32 {
        let own = values.and_then(|values| values[heavy]);
        self.share([own.unwrap_or(self.start[heavy]); 2])
    }

    pub fn shift<const N: usize>(&self, points: &mut [[f32; N]], share: f32) {
        for (at, far) in self.moves.iter().filter(|_| share != 0.) {
            if let Some(point) = points.get_mut(usize::from(*at)) {
                (0..N).for_each(|i| point[i] += far[i] * share);
            }
        }
    }
}

struct Body {
    /// As it is without a preset.
    surface: Surface,
    sliders: Sliders,
}

/// What a preset does to the body.
pub struct Size {
    pub name: String,
    /// In percent of the body as it was made.
    pub more: i32,
}

/// What a preset looks like on the body.
pub enum Shown {
    Figure(Figure),
    /// For a plain dummy, since this body cannot be covered.
    Form(Form),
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
    let names = build.presets.iter().map(|(name, _)| name.as_str());
    let all = body.moved(project, names)?.into_iter();
    let sizes = all.map(|(name, points)| Size {
        name: name.to_owned(),
        more: body.more(&points).round() as i32,
    });
    Ok(sizes.collect())
}

/// What the presets with these `names` look like, each with its name. `read` gives a file that is installed.
pub fn shown<'a>(
    project: &Project,
    build: &Build,
    names: &[&'a str],
    read: impl Fn(&str) -> Option<Vec<u8>>,
) -> io::Result<Vec<(&'a str, Shown)>> {
    let set = build.sets.iter().find(|set| is_body(set));
    let body = set.map(|set| Body::read(project, set)).transpose()?;
    let Some(body) = body.flatten() else {
        return Ok(Vec::new());
    };
    fn points_of(surface: &Surface) -> figure::Mesh<'_> {
        figure::Mesh {
            points: &surface.points,
            triangles: &surface.triangles,
        }
    }
    let is_woman = build.body.sex == Sex::Female;
    // shortcut: their own sliders do not move them here. They do little, and the seams stay closed.
    let parts = mesh::parts_of(is_woman).into_iter();
    let parts: Vec<_> = parts
        .filter_map(|file| mesh::surface(&read(&file)?))
        .collect();
    let parts: Vec<_> = parts.iter().map(points_of).collect();
    let all = body.moved(project, names.iter().copied())?;
    let shown = in_parallel(&all, |(_, points)| {
        let figure = Figure::of(points_of(&body.surface), points, &parts, is_woman);
        let form = || Cuts::of(&body.surface.points, &body.surface.triangles)?.form(points);
        figure
            .map(Shown::Figure)
            .or_else(|| form().map(Shown::Form))
    });
    let all = all.iter().zip(shown);
    Ok(all
        .filter_map(|((name, _), shown)| Some((*name, shown?)))
        .collect())
}

/// The sliders that the build moves with one of its presets.
pub fn values(build: &Build, preset: &Preset) -> io::Result<HashMap<String, Values>> {
    let mut all = presets(&preset.file)?;
    let mut own = all.remove(&preset.name).unwrap_or_default();
    for slider in &build.starts {
        let values = own.entry(slider.name.clone()).or_default();
        for (value, start) in values.iter_mut().zip(slider.start) {
            value.get_or_insert(start);
        }
    }
    Ok(own)
}

/// The sliders that each preset in a file moves.
pub fn presets(file: &Path) -> io::Result<HashMap<String, HashMap<String, Values>>> {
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
        let source = project.source(set)?;
        let Some(mut surface) = source.and_then(|file| mesh::surface(&file)) else {
            return Ok(None);
        };
        let shapes = sliders(project, set)?.0.into_values().map(|mut all| {
            all.retain(|(_, slider)| slider.kind == Kind::Shape);
            all
        });
        // The body itself has the most points, as in `surface`.
        let last = |all: &Sliders| {
            let points = all.iter().flat_map(|(_, slider)| &*slider.moves);
            points.map(|(at, _)| *at).max()
        };
        let Some(sliders) = shapes.max_by_key(last).filter(|all| !all.is_empty()) else {
            return Ok(None);
        };
        for (_, slider) in &sliders {
            slider.shift(&mut surface.points, slider.share(slider.start));
        }
        Ok(Some(Self { surface, sliders }))
    }

    /// The points of the body with each of these presets that is for it.
    fn moved<'a>(
        &self,
        project: &Project,
        names: impl Iterator<Item = &'a str>,
    ) -> io::Result<Vec<(&'a str, Vec<Point>)>> {
        let (mut files, mut all) = (HashMap::new(), Vec::new());
        for name in names {
            // Several bodies can have a preset with this name.
            for preset in project.presets.iter().filter(|p| p.name == *name) {
                if !files.contains_key(&preset.file) {
                    files.insert(&preset.file, presets(&preset.file)?);
                }
                let values = files[&preset.file].get(name);
                if let Some(points) = values.and_then(|values| self.with(values)) {
                    all.push((name, points));
                    break;
                }
            }
        }
        Ok(all)
    }

    /// Its points with this preset. `None` if that is for another body.
    fn with(&self, preset: &HashMap<String, Values>) -> Option<Vec<Point>> {
        let mut points = self.surface.points.clone();
        let mut is_known = preset.is_empty();
        for (name, slider) in &self.sliders {
            let Some([slim, heavy]) = preset.get(name) else {
                continue;
            };
            is_known = true;
            let [start_slim, start_heavy] = slider.start;
            let values = [slim.unwrap_or(start_slim), heavy.unwrap_or(start_heavy)];
            let share = slider.share(values) - slider.share(slider.start);
            slider.shift(&mut points, share);
        }
        // More than that is from a damaged file.
        (is_known && self.more(&points) < 1000.).then_some(points)
    }

    /// In percent.
    fn more(&self, points: &[Point]) -> f32 {
        (self.room(points) / self.room(&self.surface.points) - 1.) * 100.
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

/// The sliders of each shape in a set, by the name that the set gives the shape. Then these names, by
/// those in the mesh. All as BodySlide reads it.
/// shortcut: a zap that turns another one on or off is not followed. Read `zaptoggles` if one
/// is ever wrong in a picture.
pub fn sliders(
    project: &Project,
    set: &Set,
) -> io::Result<(HashMap<String, Sliders>, BTreeMap<String, String>)> {
    let source = text(&set.path)?;
    // A file can have hundreds of others before and after it.
    let own = source
        .get(set.at..)
        .filter(|own| own.starts_with("<SliderSet"));
    let own = tags(own.unwrap_or_default());
    let own = own.take_while(|tag| !(tag.end && tag.name.starts_with("SliderSet")));
    let own: Vec<_> = own.filter(|tag| !tag.end).collect();
    let main = set.folders.first().cloned().unwrap_or_default();
    let (mut names, mut folders) = (BTreeMap::new(), BTreeMap::new());
    for tag in &own {
        if matches!(tag.name, "Shape" | "BaseShapeName") {
            let shape = tag.text();
            let target = tag.attribute("target").unwrap_or(shape.clone());
            names.insert(shape.clone(), target);
            let own = tag.attribute("DataFolder").unwrap_or(main.clone());
            folders.insert(shape, own.split(';').map(str::to_owned).collect::<Vec<_>>());
        }
    }
    // What a slider does has a name, and is found by it in any of the files.
    let (mut found, mut files) = (HashMap::new(), BTreeMap::<_, BTreeMap<_, _>>::new());
    let mut all = Vec::new();
    for tag in &own {
        let about = |what| tag.attribute(what).unwrap_or_default();
        let is = |what| project::is(tag, what);
        if tag.name == "Slider" {
            let own = set.sliders.iter().find(|own| own.name == about("name"));
            // These hold points where they are.
            let own = own.filter(|_| !is("clamp"));
            let kind = match (is("uv"), is("zap")) {
                (true, _) => Kind::Texture,
                (_, true) => Kind::Cut(own.and_then(|own| own.ticked).filter(|_| !is("hidden"))),
                _ => Kind::Shape,
            };
            all.push((own, is("invert"), kind, Vec::new()));
        }
        let Some((Some(own), _, _, data)) = all.last_mut().filter(|_| tag.name == "Data") else {
            continue;
        };
        let (target, name) = (about("target"), tag.attribute("name"));
        let name = name.unwrap_or(own.name.clone());
        // Only the first for a shape counts.
        if data.iter().all(|(other, _)| *other != target) {
            data.push((target.clone(), name.clone()));
        }
        let shape = names.iter().find(|(_, own)| **own == target);
        let folders = shape.map(|(shape, _)| &folders[shape]);
        let main = slice::from_ref(&main);
        let folders = folders.filter(|_| !is("local")).map_or(main, |own| own);
        let path = tag.text().replace('/', "\\");
        if path.ends_with(".bsd") {
            // The older files are for one slider each.
            let file = project.beside(folders, &path).map(|(_, file)| file);
            let file = file.map(fs::read).transpose()?;
            let moves = file.and_then(|file| moves(&file)?.remove(""));
            found.extend(moves.map(|moves| (name, (target, Arc::new(moves)))));
        } else if let Some((file, name)) = path.rsplit_once('\\')
            && let Some(file) = project.beside(folders, file)
        {
            let names = files.entry(file).or_default();
            names.insert(name.to_owned(), target);
        }
    }
    for ((_, file), names) in files {
        let mut moves = moves(&fs::read(file)?).unwrap_or_default();
        for (name, target) in names {
            let own = moves.remove(&name);
            found.extend(own.map(|own| (name, (target, Arc::new(own)))));
        }
    }
    let mut shapes = HashMap::<_, Sliders>::new();
    for (own, turned, kind, data) in all {
        let Some(own) = own else {
            continue;
        };
        for (target, name) in data {
            let Some((_, moves)) = found.get(&name).filter(|(own, _)| *own == target) else {
                continue;
            };
            let slider = Slider {
                start: own.start,
                turned,
                kind,
                moves: moves.clone(),
            };
            let shape = shapes.entry(target).or_default();
            shape.push((own.name.clone(), slider));
        }
    }
    Ok((shapes, names))
}

/// A file with what sliders do (`.osd`): how far each of them moves which points, by its name there.
/// In one for a single slider (`.bsd`), the name is empty.
fn moves(file: &[u8]) -> Option<HashMap<String, Moves>> {
    let Some(mut rest) = file.strip_prefix(b"\0DSO") else {
        let (count, points) = file.split_first_chunk()?;
        let count = usize::try_from(u32::from_le_bytes(*count)).ok()?;
        let points = points.as_chunks::<16>().0.get(..count)?.iter();
        let points = points.map(|[a, b, _, _, far @ ..]| (u16::from_le_bytes([*a, *b]), way(far)));
        return Some(HashMap::from([(String::new(), points.collect())]));
    };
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
        let points = points.map(|[a, b, far @ ..]| (u16::from_le_bytes([*a, *b]), way(far)));
        all.insert(name, points.collect());
    }
    Some(all)
}

/// BodySlide takes what is tiny for nothing.
fn way(far: &[u8; 12]) -> Point {
    let far = far.as_chunks().0;
    let far = [far[0], far[1], far[2]].map(f32::from_le_bytes);
    far.map(|far| if far.abs() < 0.0001 { 0. } else { far })
}
