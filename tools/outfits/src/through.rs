//! Where a build lets the body come through an outfit, since a shape does not move the cloth as far
//! as the skin below it. The skin there is put back below the cloth. Only for skin that is a part of
//! the outfit, and for somebody who stands still.
use crate::mesh::Point;
use crate::plan::Build;
use crate::project::{Project, Set, local};
use crate::shape::{Change, places};
use crate::size::values;
use std::cell::OnceCell;
use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::{fs, io};

/// How far above the skin something still covers it. One is 1.43 cm.
const ABOVE: f32 = 6.;
/// How deep below the skin the cloth can be that should be above it. What is deeper is something
/// else, such as the other side of a sleeve.
const BELOW: f32 = 2.5;
/// Less is hard to see.
const SEEN: f32 = 0.1;
/// How far below the cloth the skin is put.
const UNDER: f32 = 0.2;
/// In square centimetres, so that a list only has what somebody notices.
const LEAST: f32 = 25.;

/// Puts the skin of a new outfit back below its cloth, where that is possible. Says how much of the
/// body still comes through, in square centimetres, or 0 if that is nothing to talk about any more,
/// and where most of it was, such as "321 chest". `None` if all was well, or if this cannot tell.
/// `change` is what moved, if that is known already.
pub fn mend<'a>(
    project: &Project,
    build: &Build,
    set: &'a Set,
    output: &Path,
    change: Option<Change<'a>>,
) -> io::Result<Option<String>> {
    let source = project.shapes(set).filter(|file| file.is_file());
    let Some(file) = source.map(fs::read).transpose()? else {
        return Ok(None);
    };
    let Some(places) = places(&file) else {
        return Ok(None);
    };
    if !places.iter().any(|place| place.skin == Some(true)) {
        return Ok(None);
    }
    let change = change.map_or_else(|| Change::of(project, set), Ok)?;
    let (values, none) = (values(build)?, HashMap::new());
    let mut worst: Option<(f32, f32, &str)> = None;
    let bodies = if set.weights { &[0, 1][..] } else { &[1] };
    for (heavy, mesh) in bodies.iter().zip(set.meshes()) {
        let seen = places.iter().filter(|place| place.skin.is_some());
        let shapes = seen.map(|place| {
            let (mut own, mut before) = (place.points(&file), place.points(&file));
            let gone = change.apply(&place.name, *heavy, &values, &mut own);
            match change.made.get(&place.name) {
                Some(made) => before.clone_from(&made[*heavy]),
                None => {
                    change.apply(&place.name, *heavy, &none, &mut before);
                }
            }
            let on_body = |points: &[Point]| points.iter().map(|at| place.on_body(*at)).collect();
            let mut triangles = place.triangles(&file);
            triangles.retain(|corners| corners.iter().all(|at| gone.get(*at) == Some(&false)));
            Shape {
                name: &place.name,
                skin: place.skin == Some(true),
                before: on_body(&before),
                after: on_body(&own),
                own,
                gone,
                triangles,
            }
        });
        let mut shapes: Vec<_> = shapes.collect();
        // Only the skin is moved, so this stays as it is.
        let Some(cloth) = Cloth::of(&shapes) else {
            continue;
        };
        let spots = found(&shapes, &cloth);
        let (was, part) = sum(&spots);
        let mut left = was;
        if !spots.is_empty() {
            let built = output.join(local(&mesh));
            if let Some(new) = mended(fs::read(&built)?, &mut shapes, &cloth, spots) {
                // A file that is only half there can stop the game.
                let beside = built.with_extension("new");
                let done = fs::write(&beside, new).and_then(|()| fs::rename(&beside, &built));
                if done.is_err() {
                    let _ = fs::remove_file(&beside);
                }
                done?;
                left = sum(&found(&shapes, &cloth)).0;
            }
        }
        if worst.is_none_or(|(old_left, old_was, _)| (left, was) > (old_left, old_was)) {
            worst = Some((left, was, part));
        }
    }
    let worst = worst.filter(|(_, was, _)| *was >= LEAST);
    Ok(worst.map(|(left, _, part)| {
        let left = if left < LEAST { 0. } else { left };
        format!("{left:.0} {part}")
    }))
}

struct Shape<'a> {
    name: &'a str,
    skin: bool,
    /// As its maker made it, and as the build makes it.
    before: Vec<Point>,
    after: Vec<Point>,
    /// The same as `after`, but as the file has it.
    own: Vec<Point>,
    gone: Vec<bool>,
    triangles: Vec<[usize; 3]>,
}

/// A point of the skin that comes through.
struct Spot {
    shape: usize,
    at: usize,
    /// How it gets below the cloth again.
    way: Point,
    /// How much of the skin somebody sees there.
    size: f32,
    part: &'static str,
}

/// How much comes through, and where most of it is.
fn sum(spots: &[Spot]) -> (f32, &'static str) {
    let mut parts = BTreeMap::new();
    for spot in spots {
        *parts.entry(spot.part).or_insert(0.) += spot.size;
    }
    let most = parts.iter().max_by(|a, b| a.1.total_cmp(b.1));
    (parts.values().sum(), most.map_or("", |(part, _)| part))
}

/// The finished mesh with these spots below the cloth. `None` if nothing changes.
fn mended(
    mut file: Vec<u8>,
    shapes: &mut [Shape],
    cloth: &Cloth,
    mut spots: Vec<Spot>,
) -> Option<Vec<u8>> {
    let places = places(&file)?;
    // Which point of a shape each one in the file is. Without those that BodySlide cut off.
    let own = shapes.iter().map(|shape| {
        let place = places.iter().find(|place| place.name == shape.name)?;
        let kept = (0..shape.own.len()).filter(|at| !shape.gone[*at]);
        let (points, kept) = (place.points(&file), kept.collect::<Vec<_>>());
        // If a single point is not where it should be, this is not the mesh that it knows.
        let is_near = |(a, b): (&f32, &f32)| (a - b).abs() < 0.05;
        let is_same =
            |(point, at): (&Point, &usize)| point.iter().zip(&shape.own[*at]).all(is_near);
        let all = points.len() == kept.len() && points.iter().zip(&kept).all(is_same);
        all.then_some((place, kept))
    });
    let own: Vec<_> = own.collect();
    let mut is_new = false;
    // Moved skin looks to another side than before.
    for _ in 0..4 {
        let mut again = false;
        for spot in spots {
            let there = own[spot.shape].as_ref();
            let there =
                there.and_then(|(place, kept)| Some((place, kept.binary_search(&spot.at).ok()?)));
            let Some((place, at)) = there else {
                continue;
            };
            place.shift(&mut file, at, spot.way);
            let point = &mut shapes[spot.shape].after[spot.at];
            *point = [0, 1, 2].map(|i| point[i] + spot.way[i]);
            again = true;
        }
        if !again {
            break;
        }
        is_new = true;
        spots = found(shapes, cloth);
    }
    is_new.then_some(file)
}

/// The cloth as the build makes it, and as its maker made it. Most outfits never need the second.
struct Cloth(Grid, OnceCell<Option<Grid>>);

impl Cloth {
    fn of(shapes: &[Shape]) -> Option<Self> {
        Some(Self(Self::grid(shapes, false)?, OnceCell::new()))
    }

    fn grid(shapes: &[Shape], as_made: bool) -> Option<Grid> {
        let cloth = shapes.iter().filter(|shape| !shape.skin);
        Grid::new(cloth.flat_map(move |shape| {
            let points = if as_made { &shape.before } else { &shape.after };
            let triangles = shape.triangles.iter();
            triangles.map(|corners| corners.map(|at| points[at]))
        }))
    }
}

/// The skin that comes through and did not before.
fn found(shapes: &[Shape], Cloth(now, then): &Cloth) -> Vec<Spot> {
    let mut spots = Vec::new();
    for (shape, skin) in shapes.iter().enumerate().filter(|(_, shape)| shape.skin) {
        let mut old_ways = None;
        for (at, (way, size)) in ways(&skin.after, &skin.triangles).iter().enumerate() {
            let (point, old) = (skin.after[at], skin.before[at]);
            // The other side of a glove looks away from this side of the hand, and never covers it.
            let Some(far) = now.hit(point, way.map(|to| -to), BELOW, true) else {
                continue;
            };
            if now.hit(point, *way, ABOVE, false).is_some() {
                continue;
            }
            // What its maker already left open is no news.
            let then = then.get_or_init(|| Cloth::grid(shapes, true));
            let old_ways = old_ways.get_or_insert_with(|| ways(&skin.before, &skin.triangles));
            let covered = then
                .as_ref()
                .map(|then| then.hit(old, old_ways[at].0, ABOVE, false));
            if covered.flatten().is_some() {
                spots.push(Spot {
                    shape,
                    at,
                    way: way.map(|to| -to * (far + UNDER)),
                    size: if far > SEEN { *size } else { 0. },
                    part: part(point),
                });
            }
        }
    }
    spots
}

/// Where a point is on somebody of the usual size, who looks along Y.
fn part([side, front, height]: Point) -> &'static str {
    match height {
        _ if side.abs() > 15. && height > 55. => "arms",
        ..12. => "feet",
        ..58. => "legs",
        ..76. => "hips",
        ..88. => "waist",
        ..110. if front < 0. => "back",
        ..110. => "chest",
        _ => "neck",
    }
}

/// Where the skin looks at each point, and how many square centimetres belong to it.
pub fn ways(points: &[Point], triangles: &[[usize; 3]]) -> Vec<(Point, f32)> {
    let mut all = vec![([0.; 3], 0.); points.len()];
    for corners in triangles {
        let [a, b, c] = corners.map(|at| points[at]);
        let way = cross(less(b, a), less(c, a));
        for at in corners {
            let (own, size) = &mut all[*at];
            (0..3).for_each(|i| own[i] += way[i]);
            // A third of a triangle, which is half of this.
            *size += dot(way, way).sqrt() / 6. * 2.04;
        }
    }
    for (way, _) in &mut all {
        let long = dot(*way, *way).sqrt();
        *way = way.map(|to| if long > 0. { to / long } else { 0. });
    }
    all
}

/// The triangles of the cloth, and which of them are in each cell, in the order of the cells.
pub struct Grid(Vec<[Point; 3]>, Vec<(u32, u32)>);

impl Grid {
    const CELL: f32 = 2.;
    /// Nothing is as far away as this from the middle.
    const END: f32 = 1000.;
    /// Of a damaged mesh, one triangle could go through all of them.
    const MOST: usize = 3_000_000;

    pub fn new(triangles: impl Iterator<Item = [Point; 3]>) -> Option<Self> {
        let triangles: Vec<_> = triangles.collect();
        let mut all = Vec::with_capacity(triangles.len() * 2);
        for (at, triangle) in (0..).zip(&triangles) {
            for (first, last) in Self::around(triangle)? {
                if all.len() > Self::MOST {
                    return None;
                }
                all.extend((first..=last).map(|cell| (cell, at)));
            }
        }
        all.sort_unstable();
        Some(Self(triangles, all))
    }

    /// The cells around these points, as rows from the first to the last. `None` for a damaged mesh.
    pub fn around(points: &[Point]) -> Option<impl Iterator<Item = (u32, u32)> + use<>> {
        let is_near = |point: &Point| point.iter().all(|at| at.abs() < Self::END);
        let all = |i: usize| points.iter().map(move |point| point[i]);
        let [x, y, z] = [0, 1, 2].map(|i| {
            let ends = [
                all(i).fold(f32::MAX, f32::min),
                all(i).fold(f32::MIN, f32::max),
            ];
            ends.map(|at| ((at + Self::END) / Self::CELL) as u32)
        });
        // Each number is below 1024.
        let row = move |x: u32, y: u32| (x << 20 | y << 10 | z[0], x << 20 | y << 10 | z[1]);
        let rows = (x[0]..=x[1]).flat_map(move |x| (y[0]..=y[1]).map(move |y| row(x, y)));
        points.iter().all(is_near).then_some(rows)
    }

    /// Whether there is a triangle this near, on this way or the other way around.
    pub fn is_beside(&self, from: Point, way: Point, far: f32) -> bool {
        let mut ways = [way, way.map(|to| -to)].into_iter();
        ways.any(|way| self.hit(from, way, far, false).is_some())
    }

    /// How far it is to the first triangle, if there is one on this way. `facing` leaves those out that
    /// show their back.
    pub fn hit(&self, from: Point, way: Point, far: f32, facing: bool) -> Option<f32> {
        let to = [0, 1, 2].map(|i| from[i] + way[i] * far);
        let near = Self::around(&[from, to])?.flat_map(|(first, last)| {
            let start = self.1.partition_point(|(cell, _)| *cell < first);
            let row = self.1[start..].iter();
            row.take_while(move |(cell, _)| *cell <= last)
        });
        let hits = near.filter_map(|(_, at)| meets(from, way, &self.0[*at as usize]));
        let hits = hits.filter(|(_, faces)| *faces || !facing);
        let hits = hits.map(|(far, _)| far);
        hits.filter(|at| *at <= far).min_by(f32::total_cmp)
    }
}

/// How far a line goes until it meets a triangle (Möller and Trumbore), and whether that looks at where
/// the line comes from.
fn meets(from: Point, way: Point, [a, b, c]: &[Point; 3]) -> Option<(f32, bool)> {
    let (one, other) = (less(*b, *a), less(*c, *a));
    let across = cross(way, other);
    let size = dot(one, across);
    let start = less(from, *a);
    let u = dot(start, across) / size;
    // Most end here.
    if !(0. ..=1.).contains(&u) {
        return None;
    }
    let down = cross(start, one);
    let v = dot(way, down) / size;
    // Not a number if they never meet, and then nothing here is true.
    (v >= 0. && u + v <= 1.)
        .then(|| (dot(other, down) / size, size > 0.))
        .filter(|(far, _)| *far >= 0.)
}

pub fn less(a: Point, b: Point) -> Point {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: Point, b: Point) -> Point {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

pub fn dot(a: Point, b: Point) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A plate that looks to the front, so far away from the middle, before and after the build.
    fn plate(skin: bool, half: f32, before: f32, after: f32) -> Shape<'static> {
        let at = |front: f32| {
            let corners = [(half, 85.), (-half, 85.), (half, 105.), (-half, 105.)];
            corners.map(|(x, z)| [x, front, z]).to_vec()
        };
        Shape {
            name: "",
            skin,
            before: at(before),
            after: at(after),
            own: Vec::new(),
            gone: Vec::new(),
            triangles: vec![[0, 1, 2], [2, 1, 3]],
        }
    }

    #[test]
    fn only_counts_what_the_build_uncovers() {
        let skin = |after| plate(true, 5., 5., after);
        let sum = |shapes: &[Shape]| sum(&found(shapes, &Cloth::of(shapes).unwrap())).0.round();
        assert_eq!(sum(&[skin(6.), plate(false, 20., 5.5, 5.5)]), 408.);
        // It is still covered, or so close that nobody can see it.
        assert_eq!(sum(&[skin(5.4), plate(false, 20., 5.5, 5.5)]), 0.);
        assert_eq!(sum(&[skin(5.55), plate(false, 20., 5.5, 5.5)]), 0.);
        // Another layer above it, or the back of something that never was above it.
        let coat = plate(false, 20., 9., 9.);
        assert_eq!(sum(&[skin(6.), plate(false, 20., 5.5, 5.5), coat]), 0.);
        assert_eq!(sum(&[skin(9.), plate(false, 20., 5.5, 5.5)]), 0.);
        // Its maker made it like that.
        assert_eq!(sum(&[skin(6.), plate(false, 20., 4.5, 5.5)]), 0.);
        // Nothing to compare, and a damaged mesh.
        assert_eq!(sum(&[skin(6.)]), 0.);
        assert!(Cloth::of(&[skin(6.), plate(false, f32::NAN, 5.5, 5.5)]).is_none());
        assert!(Cloth::of(&[skin(6.), plate(false, 9999., 5.5, 5.5)]).is_none());
    }

    #[test]
    fn says_where_it_is() {
        for (point, place) in [
            ([0., 6., 100.], "chest"),
            ([4., -6., 95.], "back"),
            ([25., 0., 80.], "arms"),
            ([0., 8., 80.], "waist"),
            ([9., 0., 65.], "hips"),
            ([9., 0., 40.], "legs"),
            ([9., 0., 3.], "feet"),
            ([0., 3., 114.], "neck"),
        ] {
            assert_eq!(part(point), place);
        }
    }
}
