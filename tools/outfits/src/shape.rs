//! The mesh that a build will make, for a window that shows it before that. Its points are where
//! BodySlide moves them to, and what it cuts off is gone.
//! shortcut: it keeps the normals of the mesh before, so its light is a little off. Compute them if
//! somebody can see that.
use crate::fit;
use crate::mesh::Point;
use crate::nif::{Rest, head_in};
use crate::plan::Build;
use crate::project::{Project, Set};
use crate::size::{Kind, Slider, Sliders, Values, sliders, values};
use crate::via;
use std::collections::{BTreeMap, HashMap};
use std::ops::Range;
use std::{fs, io};

/// For a heavy body, as in all pictures. `None` if this cannot tell how it will look.
pub fn shaped(project: &Project, build: &Build, set: &Set) -> io::Result<Option<Vec<u8>>> {
    via::with(project, set, |set| {
        let source = project.shapes(set).filter(|file| file.is_file());
        let Some(mut file) = source.map(fs::read).transpose()? else {
            return Ok(None);
        };
        let (change, values) = (Change::of(project, set)?, values(build)?);
        let change = |shape: &str, points: &mut [Point]| change.apply(shape, 1, &values, points);
        Ok(reshape(&mut file, change).map(|()| file))
    })
}

/// What the sliders do with the points of an outfit.
pub struct Change<'a> {
    pub set: &'a Set,
    pub shapes: HashMap<String, Sliders>,
    /// By the names in the mesh.
    pub names: BTreeMap<String, String>,
    /// Where the points of a slim and of a heavy one are before that, if not where the file has them.
    pub starts: HashMap<String, [Vec<Point>; 2]>,
    /// The same for how the mod has them, if that is not where they are without a preset.
    pub made: HashMap<String, [Vec<Point>; 2]>,
}

impl<'a> Change<'a> {
    pub fn of(project: &Project, set: &'a Set) -> io::Result<Self> {
        if let Some(fit) = &set.fit {
            return fit::change(project, set, fit);
        }
        let (shapes, names) = sliders(project, set)?;
        Ok(Self {
            set,
            shapes,
            names,
            starts: HashMap::new(),
            made: HashMap::new(),
        })
    }

    /// Moves the points of a shape in the mesh, and says which of them are cut off. Without a value,
    /// a slider is where the maker of the outfit left it.
    pub fn apply(
        &self,
        shape: &str,
        heavy: usize,
        values: &HashMap<String, Values>,
        points: &mut [Point],
    ) -> Vec<bool> {
        let start = self.starts.get(shape).map(|own| &own[heavy]);
        if let Some(start) = start.filter(|own| own.len() == points.len()) {
            points.copy_from_slice(start);
        }
        for (name, slider) in self.sliders(shape) {
            if slider.kind == Kind::Shape {
                slider.shift(points, slider.on(heavy, values.get(name)));
            }
        }
        self.gone(shape, values, points.len())
    }

    /// Which of its points are cut off. That is the same for all bodies.
    pub fn gone(&self, shape: &str, values: &HashMap<String, Values>, count: usize) -> Vec<bool> {
        let mut gone = vec![false; count];
        for (name, slider) in self.sliders(shape) {
            let Kind::Cut(ticked) = slider.kind else {
                continue;
            };
            let is_off = || slider.on(1, values.get(name)) > 0.;
            if self.set.off.contains(name) || ticked.unwrap_or_else(is_off) {
                for (at, _) in slider.moves.iter().filter(|(_, far)| *far != [0.; 3]) {
                    if let Some(gone) = gone.get_mut(usize::from(*at)) {
                        *gone = true;
                    }
                }
            }
        }
        gone
    }

    /// Those of a shape in the mesh.
    pub fn sliders(&self, shape: &str) -> &[(String, Slider)] {
        let shape = self.names.get(shape).map_or(shape, |name| name);
        self.shapes.get(shape).map_or(&[], |all| all)
    }
}

/// Where a shape has its points and triangles in the file.
pub struct Place {
    pub name: String,
    /// Whether it is skin. `None` if nobody sees it.
    pub skin: Option<bool>,
    /// The first point, how many bytes each one has, and how many there are.
    points: (usize, usize, usize),
    triangles: Vec<Range<usize>>,
    /// How its points are turned (the first nine), moved and scaled against the body.
    against: Option<[f32; 13]>,
}

impl Place {
    pub fn points(&self, file: &[u8]) -> Vec<Point> {
        let (first, size, count) = self.points;
        let points = (0..count).map(|at| &file[first + at * size..]);
        points.map(point).collect()
    }

    pub fn count(&self) -> usize {
        self.points.2
    }

    /// How far a point in the file moves if `on_body` sees it move this far.
    pub fn in_file(&self, far: Point) -> Point {
        self.against.map_or(far, |[turn @ .., _, _, _, scale]| {
            [0, 3, 6].map(|n| (0..3).map(|i| turn[n + i] * far[i]).sum::<f32>() * scale)
        })
    }

    /// Moves a point in the file this far, as `on_body` sees it.
    pub fn shift(&self, file: &mut [u8], at: usize, far: Point) {
        let own = self.in_file(far);
        let (first, size, _) = self.points;
        let place = &mut file[first + at * size..][..12];
        let old = point(place);
        let new = [0, 1, 2].map(|i| old[i] + own[i]);
        place.copy_from_slice(new.map(f32::to_le_bytes).as_flattened());
    }

    pub fn triangles(&self, file: &[u8]) -> Vec<[usize; 3]> {
        let corners = self
            .triangles
            .iter()
            .flat_map(|own| file[own.clone()].as_chunks::<2>().0);
        let corners: Vec<_> = corners
            .map(|at| usize::from(u16::from_le_bytes(*at)))
            .collect();
        // Those of a damaged mesh can name a point that is not there.
        let all = corners.as_chunks().0.iter();
        let all = all.filter(|corners| corners.iter().all(|at| *at < self.count()));
        all.copied().collect()
    }

    /// Where a point is on somebody. Each shape of a mesh can start from another place.
    pub fn on_body(&self, point: Point) -> Point {
        let Some([turn @ .., x, y, z, scale]) = self.against else {
            return point;
        };
        let own = [point[0] - x, point[1] - y, point[2] - z];
        [0, 1, 2].map(|i| (0..3).map(|n| turn[n * 3 + i] * own[n]).sum::<f32>() / scale)
    }
}

pub fn point(bytes: &[u8]) -> Point {
    let own = bytes.as_chunks().0;
    [own[0], own[1], own[2]].map(f32::from_le_bytes)
}

/// Lets `change` move the points of each shape, by its name, and say which of them are cut off.
fn reshape(file: &mut [u8], change: impl Fn(&str, &mut [Point]) -> Vec<bool>) -> Option<()> {
    for place in places(file)? {
        let (first, size, count) = place.points;
        let place_of = |at: usize| first + at * size..first + at * size + 12;
        let mut points = place.points(file);
        let gone = change(&place.name, &mut points);
        // Points that no triangle has would still count for how large the whole thing is.
        let kept = gone.iter().position(|gone| !gone).unwrap_or(0);
        for at in 0..count {
            let point = points[if gone[at] { kept } else { at }];
            file[place_of(at)].copy_from_slice(point.map(f32::to_le_bytes).as_flattened());
        }
        for triangles in place.triangles {
            for corners in file[triangles]
                .as_chunks_mut::<2>()
                .0
                .as_chunks_mut::<3>()
                .0
            {
                let is_gone = |at: &[u8; 2]| gone.get(usize::from(u16::from_le_bytes(*at)));
                if corners.iter().any(|at| is_gone(at) == Some(&true)) {
                    // Without a side it has nothing to see.
                    corners.fill((kept as u16).to_le_bytes());
                }
            }
        }
    }
    Some(())
}

/// `None` if it is no mesh for the Special Edition. The layout is the public description of the
/// NifTools project, nif.xml.
pub fn places(file: &[u8]) -> Option<Vec<Place>> {
    let head = head_in(file)?;
    let mut end = usize::try_from(head.end).ok()?;
    let mut blocks = Vec::new();
    for (kind, size) in &head.blocks {
        let start = end;
        end = start.checked_add(usize::try_from(*size).ok()?)?;
        blocks.push((&**kind, start..end));
        file.get(start..end)?;
    }
    let mut all = Vec::new();
    for (kind, own) in &blocks {
        match *kind {
            b"BSTriShape" | b"BSSubIndexTriShape" => (),
            // Of the older Skyrim.
            b"NiTriShape" | b"NiTriStrips" => return None,
            _ => continue,
        }
        let mut rest = Rest(&file[own.clone()]);
        let name = head.names.get(rest.number(4)?);
        let more = rest.number(4)?;
        // What is linked to it, where it is, and how far it goes.
        rest.take(more.checked_mul(4)?.checked_add(4 + 4 + 52 + 4 + 16)?)?;
        let skin = rest.number(4)?;
        let shader = rest.number(4)?;
        rest.take(4)?;
        let about = rest.take(8)?;
        let (corners, count) = (rest.number(2)? * 6, rest.number(2)?);
        let block = |at: usize, kind: &[u8]| {
            let own = blocks.get(at).filter(|own| own.0 == kind)?;
            Some(Rest(&file[own.1.clone()]))
        };
        // The game gives skin its colour with this kind.
        const SKIN: usize = 5;
        let shader = block(shader, b"BSLightingShaderProperty");
        let bones = blocks
            .get(skin)
            .and_then(|(_, own)| Rest(&file[own.clone()]).number(4));
        let bones = bones.and_then(|at| block(at, b"NiSkinData"));
        let mut place = Place {
            name: String::from_utf8_lossy(name.map_or(&[], |name| name)).into_owned(),
            skin: shader.and_then(|mut own| Some(own.number(4)? == SKIN)),
            points: (0, 0, 0),
            triangles: Vec::new(),
            against: bones.and_then(|mut own| {
                let all = own.take(52)?.as_chunks().0.iter();
                let all: Vec<_> = all.map(|own| f32::from_le_bytes(*own)).collect();
                all.try_into().ok()
            }),
        };
        if rest.number(4)? > 0 {
            let first = own.end - rest.0.len();
            let size = usize::from(about[0] & 0xF) * 4;
            rest.take(count * size)?;
            let start = own.end - rest.0.len();
            rest.take(corners)?;
            place.points = (first, size, count);
            place.triangles.push(start..start + corners);
        } else {
            // One with bones has them in another block.
            let Some((_, skin)) = blocks.get(skin) else {
                continue;
            };
            let part = Rest(file[skin.clone()].get(4..)?).number(4)?;
            let (_, own) = blocks
                .get(part)
                .filter(|(kind, _)| *kind == b"NiSkinPartition")?;
            in_parts(file, own, &mut place)?;
        }
        if place.points.1 < 12 {
            return None;
        }
        all.push(place);
    }
    Some(all)
}

fn in_parts(file: &[u8], own: &Range<usize>, place: &mut Place) -> Option<()> {
    let mut rest = Rest(&file[own.clone()]);
    let parts = rest.number(4)?;
    let (length, size) = (rest.number(4)?, rest.number(4)?);
    rest.take(8)?;
    place.points = (own.end - rest.0.len(), size, length.checked_div(size)?);
    rest.take(length)?;
    for _ in 0..parts {
        let mut next = || rest.number(2);
        let [points, corners] = [next()?, next()? * 3];
        let [bones, strips, weights] = [next()?, next()?, next()?];
        rest.take(bones * 2)?;
        for size in [2, 4 * weights] {
            let is_there = rest.number(1)? != 0;
            rest.take(if is_there { points * size } else { 0 })?;
        }
        let lengths: Option<Vec<_>> = (0..strips).map(|_| rest.number(2)).collect();
        let in_strips: usize = lengths?.iter().sum();
        if rest.number(1)? != 0 {
            rest.take(2 * if strips > 0 { in_strips } else { corners })?;
        }
        let is_there = rest.number(1)? != 0;
        rest.take(if is_there { points * weights } else { 0 })?;
        rest.take(2 + 8)?;
        // These count the points of the whole shape, and those before only the own ones.
        let start = own.end - rest.0.len();
        rest.take(corners * 2)?;
        place.triangles.push(start..start + corners * 2);
    }
    Some(())
}
