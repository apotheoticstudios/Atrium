//! Where a build lets the body come through an outfit, since a shape does not move the cloth as far
//! as the skin below it. Only for skin that is a part of the outfit, and for somebody who stands
//! still.
use crate::mesh::Point;
use crate::plan::Build;
use crate::project::{Project, Set};
use crate::shape::{Change, places};
use std::collections::{BTreeMap, HashMap};
use std::{fs, io};

/// How far above the skin something still covers it. One is 1.43 cm.
const ABOVE: f32 = 6.;
/// How deep below the skin the cloth is that should be above it. Less is hard to see, and more is
/// something else, such as the other side of a sleeve.
const BELOW: [f32; 2] = [0.1, 1.5];
/// In square centimetres, so that a list only has what somebody notices.
const LEAST: f32 = 25.;

/// How much of the body comes through, in square centimetres, and where most of it is, such as
/// "321 chest". `None` if it is nothing to talk about, or if this cannot tell.
pub fn through(project: &Project, build: &Build, set: &Set) -> io::Result<Option<String>> {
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
    let mut change = Change::of(project, build, set)?;
    let bodies = if set.weights { &[0, 1][..] } else { &[1] };
    let mut shapes = |heavy: usize| -> Vec<Shape> {
        let all = |change: &Change| {
            let seen = places.iter().filter(|place| place.skin.is_some());
            let all = seen.map(|place| {
                let mut points = place.points(&file);
                let gone = change.apply(&place.name, heavy, &mut points);
                (
                    place,
                    points.into_iter().map(|at| place.on_body(at)).collect(),
                    gone,
                )
            });
            all.collect::<Vec<(_, Vec<Point>, _)>>()
        };
        let after = all(&change);
        // As its maker made it.
        let values = std::mem::take(&mut change.values);
        let before = all(&change);
        change.values = values;
        let both = after.into_iter().zip(before);
        let both = both.map(|((place, after, gone), (_, before, _))| {
            let mut triangles = place.triangles(&file);
            triangles.retain(|corners| corners.iter().all(|at| gone.get(*at) == Some(&false)));
            Shape {
                skin: place.skin == Some(true),
                before,
                after,
                triangles,
            }
        });
        both.collect()
    };
    let worst = bodies.iter().filter_map(|heavy| {
        let parts = found(&shapes(*heavy))?;
        let all: f32 = parts.values().sum();
        let most = parts.into_iter().max_by(|a, b| a.1.total_cmp(&b.1))?;
        Some((all, most.0))
    });
    let worst = worst
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .filter(|(all, _)| *all >= LEAST);
    Ok(worst.map(|(all, part)| format!("{all:.0} {part}")))
}

struct Shape {
    skin: bool,
    /// As its maker made it, and as the build makes it.
    before: Vec<Point>,
    after: Vec<Point>,
    triangles: Vec<[usize; 3]>,
}

/// How much comes through at each part of the body.
fn found(shapes: &[Shape]) -> Option<BTreeMap<&'static str, f32>> {
    let cloth = |after: bool| {
        let cloth = shapes.iter().filter(|shape| !shape.skin);
        Grid::new(cloth.flat_map(move |shape| {
            let points = if after { &shape.after } else { &shape.before };
            shape
                .triangles
                .iter()
                .map(|corners| corners.map(|at| points[at]))
        }))
    };
    let (now, mut then) = (cloth(true)?, None);
    let mut parts = BTreeMap::new();
    for skin in shapes.iter().filter(|shape| shape.skin) {
        let (ways, old_ways) = (
            ways(&skin.after, &skin.triangles),
            ways(&skin.before, &skin.triangles),
        );
        for (at, (way, size)) in ways.iter().enumerate() {
            let (point, old) = (skin.after[at], skin.before[at]);
            let is_below = now
                .hit(point, way.map(|to| -to), BELOW[1])
                .is_some_and(|far| far > BELOW[0]);
            if !is_below || now.hit(point, *way, ABOVE).is_some() {
                continue;
            }
            // What its maker already left open is no news.
            if then.is_none() {
                then = Some(cloth(false)?);
            }
            if then.as_ref()?.hit(old, old_ways[at].0, ABOVE).is_some() {
                *parts.entry(part(point)).or_default() += size;
            }
        }
    }
    Some(parts)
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
fn ways(points: &[Point], triangles: &[[usize; 3]]) -> Vec<(Point, f32)> {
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

/// The triangles of the cloth, by where they are.
struct Grid(HashMap<[i32; 3], Vec<[Point; 3]>>);

impl Grid {
    const CELL: f32 = 3.;
    /// Of a damaged mesh, one triangle could go through all of them.
    const MOST: usize = 3_000_000;

    fn new(triangles: impl Iterator<Item = [Point; 3]>) -> Option<Self> {
        let (mut all, mut count) = (HashMap::<_, Vec<_>>::new(), 0);
        for triangle in triangles {
            let ends = Self::around(&triangle)?;
            count += ends
                .iter()
                .map(|own| own.clone().count())
                .product::<usize>();
            if count > Self::MOST {
                return None;
            }
            for cell in cells(ends) {
                all.entry(cell).or_default().push(triangle);
            }
        }
        Some(Self(all))
    }

    fn around(points: &[Point]) -> Option<[std::ops::RangeInclusive<i32>; 3]> {
        let is_near = |point: &Point| point.iter().all(|at| at.abs() < 1000.);
        let all = |i: usize| points.iter().map(move |point| point[i]);
        let ends = [0, 1, 2].map(|i| {
            let ends = [
                all(i).fold(f32::MAX, f32::min),
                all(i).fold(f32::MIN, f32::max),
            ];
            let [first, last] = ends.map(|at| (at / Self::CELL).floor() as i32);
            first..=last
        });
        points.iter().all(is_near).then_some(ends)
    }

    /// How far it is to the first triangle, if there is one on this way.
    fn hit(&self, from: Point, way: Point, far: f32) -> Option<f32> {
        let to = [0, 1, 2].map(|i| from[i] + way[i] * far);
        let near = cells(Self::around(&[from, to])?).filter_map(|cell| self.0.get(&cell));
        let hits = near
            .flatten()
            .filter_map(|triangle| meets(from, way, triangle));
        hits.filter(|at| *at <= far).min_by(f32::total_cmp)
    }
}

fn cells([x, y, z]: [std::ops::RangeInclusive<i32>; 3]) -> impl Iterator<Item = [i32; 3]> {
    x.flat_map(move |x| {
        let z = z.clone();
        y.clone()
            .flat_map(move |y| z.clone().map(move |z| [x, y, z]))
    })
}

/// How far a line goes until it meets a triangle (Möller and Trumbore).
fn meets(from: Point, way: Point, [a, b, c]: &[Point; 3]) -> Option<f32> {
    let (one, other) = (less(*b, *a), less(*c, *a));
    let across = cross(way, other);
    let size = dot(one, across);
    let start = less(from, *a);
    let u = dot(start, across) / size;
    let down = cross(start, one);
    let v = dot(way, down) / size;
    // Not a number if they never meet, and then nothing here is true.
    (u >= 0. && v >= 0. && u + v <= 1.)
        .then(|| dot(other, down) / size)
        .filter(|far| *far >= 0.)
}

fn less(a: Point, b: Point) -> Point {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: Point, b: Point) -> Point {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn dot(a: Point, b: Point) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A plate that looks to the front, so far away from the middle, before and after the build.
    fn plate(skin: bool, half: f32, before: f32, after: f32) -> Shape {
        let at = |front: f32| {
            let corners = [(half, 85.), (-half, 85.), (half, 105.), (-half, 105.)];
            corners.map(|(x, z)| [x, front, z]).to_vec()
        };
        Shape {
            skin,
            before: at(before),
            after: at(after),
            triangles: vec![[0, 1, 2], [2, 1, 3]],
        }
    }

    #[test]
    fn only_counts_what_the_build_uncovers() {
        let skin = |after| plate(true, 5., 5., after);
        let sum = |shapes: &[Shape]| found(shapes).unwrap().values().sum::<f32>().round();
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
        assert!(found(&[skin(6.), plate(false, f32::NAN, 5.5, 5.5)]).is_none());
        assert!(found(&[skin(6.), plate(false, 9999., 5.5, 5.5)]).is_none());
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
