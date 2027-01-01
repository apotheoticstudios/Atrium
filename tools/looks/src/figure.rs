//! A body as it stands in the game, in plain underwear and without its skin. The outfit builder uses this file too.
//!
//! A `Figure` is the only thing of a body that goes to a window. Its fields are private, so nobody can make one that
//! is not covered: at the chest of women and at the hips of everybody, the mesh itself is taken out, and a cloth that
//! is made new from the outline takes its place. If a body is not as this expects it, there is no figure at all.
use crate::cloth::{Field, Point, Sheet, dot, ends, loops, minus, split, straight};
use crate::form::Parts;
use std::collections::{HashMap, HashSet};
use std::ops::Range;

const AXES: [usize; 3] = [0, 1, 2];

/// A mesh of the game, in its units: a person is about 128 high, and the ground is at 0.
#[derive(Clone, Copy)]
pub struct Mesh<'a> {
    pub points: &'a [Point],
    pub triangles: &'a [[u16; 3]],
}

/// Somebody who can be shown.
pub struct Figure {
    points: Vec<Point>,
    /// The way out. The shorter it is, the less light gets there, as in a fold.
    normals: Vec<Point>,
    triangles: Vec<[u16; 3]>,
}

/// A part of the body that is covered: all around it, between two heights.
struct Place {
    low: f32,
    high: f32,
    /// How much higher it begins farther out, as at a leg.
    rise: f32,
    /// From this height on it is tight all around the body, and goes straight over what is hollow.
    tight: f32,
    /// A thousandth of the height of the body.
    h: f32,
}

impl Place {
    /// Below zero inside of it, and then how far it is to its edge.
    fn beyond(&self, [x, _, z]: Point) -> f32 {
        // Straight up from 40 on until it is 80 higher, but without a corner at both ends. It is never above that.
        let round = 40. * self.h;
        let up = |from: f32| {
            let out = (x.abs() - from).max(0.);
            (out.min(round).powi(2) / round / 2. + (out - round).max(0.)) * self.rise
        };
        let out = if self.rise > 0. {
            up(40. * self.h) - up((40. + 80. / self.rise) * self.h)
        } else {
            0.
        };
        (z - self.high).max((self.low + out - z) / (1. + self.rise * self.rise).sqrt())
    }

    /// Makes it larger until all of these are well inside. `None` if that would be far too much, as with a damaged
    /// preset.
    fn around(mut self, all: impl Iterator<Item = Point>, most: f32) -> Option<Self> {
        let (low, high) = (self.low, self.high);
        for point in all {
            let inside = 14. * self.h;
            self.high = self.high.max(point[2] + inside);
            let rest = self.beyond(point).max(-inside) + inside;
            if rest > 0. && point[2] < (low + high) / 2. {
                self.low -= rest * (1. + self.rise * self.rise).sqrt();
            }
        }
        let is_near = low - self.low < most * self.h && self.high - high < most * self.h;
        is_near.then_some(self)
    }
}

/// How far the mesh goes on below the edge of the cloth, so that there is no gap.
const BELOW: f32 = 10.;
/// How far beside the edge the mesh begins to come nearer to the cloth.
const BESIDE: f32 = 24.;
/// How far the cloth is from the body.
const OUT: f32 = 0.25;

impl Figure {
    /// Of a body as it is built, with its points where the sliders move them. `more` are its hands, feet and head,
    /// and those that do not fit are left out.
    pub fn of(body: Mesh, now: &[Point], more: &[Mesh], is_woman: bool) -> Option<Self> {
        let Mesh { points, .. } = body;
        let moved = Mesh {
            points: now,
            ..body
        };
        let is_whole = points.len() == now.len() && body.is_whole() && moved.is_whole();
        let heights = || points.iter().map(|point| point[2]);
        let top = heights().fold(f32::MIN, f32::max);
        let low = heights().fold(f32::MAX, f32::min);
        if !is_whole || !(80. ..160.).contains(&top) || !(-5. ..top * 0.2).contains(&low) {
            return None;
        }
        let h = top / 1000.;
        let mut triangles = body.joined();
        let parts = Parts::of(points)?;
        let mut is_arm: Vec<bool> = points.iter().map(|point| parts.is_arm(*point)).collect();
        let without_arms = |triangles: &[[u16; 3]], is_arm: &[bool]| -> Vec<[u16; 3]> {
            let all = triangles.iter().copied();
            all.filter(|corners| !corners.iter().all(|at| is_arm[usize::from(*at)]))
                .collect()
        };
        let trunk = without_arms(&triangles, &is_arm);

        let mut now = now.to_vec();
        let mut is_gone = vec![false; now.len()];
        // The light of the body itself, before anything of it goes below the cloth.
        let mut ways = normals(&now, &triangles);
        let mut sheets = Vec::new();
        let mut own = Vec::new();

        let hips = hips(points, &trunk, h)?;
        // Some bodies come with underwear and have nothing below it. Their outline is not known there.
        let is_cut = |end: &Vec<Edge>| {
            let [x, _, z] = middle(end, points);
            let is_end = z > 950. * h || z < hips.low - 100. * h || x.abs() > 150. * h;
            !is_end && around(end, points) > 280. * h
        };
        if open(&triangles).iter().any(is_cut) {
            return None;
        }
        let of_trunk: Vec<usize> = (0..points.len()).filter(|at| !is_arm[*at]).collect();
        let all = || of_trunk.iter().copied();
        let core =
            |at: &usize| hips.beyond(points[*at]) < -14. * h && points[*at][0].abs() < 60. * h;
        let core: Vec<usize> = all().filter(core).collect();
        let hips = Place { ..hips }.around(core.iter().map(|at| now[*at]), 100.)?;
        let field = wrapped(&now, &trunk, &hips, [26., 28., 18.], 1.)?;
        cut(
            &mut triangles,
            &mut now,
            &mut ways,
            &mut is_arm,
            &mut is_gone,
            &hips,
        )?;
        lay_below(&mut now, &ways, &is_arm, &field, &hips, &mut own);
        core.iter().for_each(|at| is_gone[*at] = true);
        sheets.extend(cloth(&field, &hips)?);

        let trunk = without_arms(&triangles, &is_arm);
        let chest = chest(points, &is_arm, h, is_woman)?;
        let core = |at: &usize| chest.beyond(points[*at]) < -14. * h;
        let core: Vec<usize> = all().filter(core).collect();
        let chest = Place { ..chest }.around(core.iter().map(|at| now[*at]), 200.)?;
        let field = wrapped(&now, &trunk, &chest, [8., 28., 20.], 0.8)?;
        if is_woman {
            cut(
                &mut triangles,
                &mut now,
                &mut ways,
                &mut is_arm,
                &mut is_gone,
                &chest,
            )?;
            lay_below(&mut now, &ways, &is_arm, &field, &chest, &mut own);
            core.iter().for_each(|at| is_gone[*at] = true);
            sheets.extend(cloth(&field, &chest)?);
        } else {
            // The mesh stays, and lies down on the cloth, softly at its edges.
            for at in all().filter(|at| !is_gone[*at]) {
                let share = (-chest.beyond(now[at]) / (20. * h)).clamp(0., 1.);
                if let Some((far, way)) = field.at(now[at]).filter(|_| share > 0.) {
                    AXES.iter()
                        .for_each(|i| now[at][*i] -= way[*i] * far * share);
                    own[at] = Some((way, share));
                }
            }
        }

        let mut skin = outside(&now, &triangles, &is_gone)?;
        let mut solid = triangles;
        // Where the head, the hands and the feet belong.
        let seen: HashSet<u16> = skin.iter().flatten().copied().collect();
        let mut ends = open(&solid);
        ends.retain(|end| end.iter().flatten().all(|at| seen.contains(at)));
        ends.retain(|end| around(end, &now) > 60. * h);
        let neck = |end: &[Edge]| middle(end, &now)[2];
        ends.sort_by(|a, b| neck(b).total_cmp(&neck(a)));
        for part in more.iter().filter(|part| part.is_whole()) {
            let Some((own, all)) = placed(*part, &mut ends, &now, h) else {
                continue;
            };
            let first = u16::try_from(now.len()).ok()?;
            u16::try_from(now.len() + own.len()).ok()?;
            now.extend(own);
            let all = all.into_iter().map(|corners| corners.map(|at| at + first));
            skin.extend(all.clone());
            solid.extend(all);
        }
        own.resize(now.len(), None);
        let mut normals = normals(&now, &skin);
        for (normal, own) in normals.iter_mut().zip(own) {
            if let Some((way, share)) = own {
                *normal = straight(between(straight(*normal), way, share));
            }
        }
        // What has no part there is closed, as with a plain dummy.
        for end in &ends {
            let first = u16::try_from(now.len()).ok()?;
            let way = straight(end.iter().fold([0.; 3], |sum, [a, b]| {
                let [a, b] = [*a, *b].map(|at| now[usize::from(at)]);
                let own = across([b, a, middle(end, &now)]);
                AXES.map(|i| sum[i] + own[i])
            }));
            let corners = end.iter().flatten().map(|at| now[usize::from(*at)]);
            let corners: Vec<_> = corners.chain([middle(end, &now)]).collect();
            let last = first + u16::try_from(corners.len()).ok()? - 1;
            skin.extend((first..last).step_by(2).map(|at| [at + 1, at, last]));
            normals.extend(corners.iter().map(|_| way));
            now.extend(corners);
        }
        let mut figure = Self {
            points: Vec::new(),
            normals: Vec::new(),
            triangles: Vec::new(),
        };
        let air = air(&now, &solid)?;
        figure.add(&now, &normals, &skin, &|place, way| {
            open_to(&air, place, way)
        })?;
        for Sheet {
            points,
            normals,
            triangles,
        } in &sheets
        {
            figure.add(points, normals, triangles, &|place, way| {
                CLOTH * open_to(&air, place, way)
            })?;
        }
        Some(figure)
    }

    /// Only the points that a triangle needs.
    fn add(
        &mut self,
        points: &[Point],
        normals: &[Point],
        all: &[[u16; 3]],
        light: &dyn Fn(Point, Point) -> f32,
    ) -> Option<()> {
        let mut known = HashMap::new();
        for corners in all {
            let mut own = [0; 3];
            for (own, at) in own.iter_mut().zip(corners) {
                let next = u16::try_from(self.points.len()).ok()?;
                *own = *known.entry(*at).or_insert(next);
                if *own == next {
                    let [point, way] = [points, normals].map(|all| all[usize::from(*at)]);
                    let light = light(point, way);
                    self.points.push(point);
                    self.normals.push(way.map(|n| n * light));
                }
            }
            self.triangles.push(own);
        }
        Some(())
    }

    /// For a window that turns it around, as base64 with the lowest byte first: the points and their ways out as
    /// three numbers of four bytes each, and the triangles as three of two bytes.
    pub fn model(&self) -> [String; 3] {
        let numbers = |all: &[Point]| {
            let bytes = all.iter().flatten().flat_map(|n| n.to_le_bytes());
            base64(&bytes.collect::<Vec<_>>())
        };
        let corners = self.triangles.iter().flatten();
        let corners: Vec<u8> = corners.flat_map(|at| at.to_le_bytes()).collect();
        [
            numbers(&self.points),
            numbers(&self.normals),
            base64(&corners),
        ]
    }

    /// How near it is at each dot of a picture and how light, as `picture` has them but finer.
    fn seen(&self) -> [Vec<f32>; 2] {
        let (wide, tall) = (WIDE * FINER, TALL * FINER);
        let scale = tall as f32 * 0.96 / TALLEST;
        let (sin, cos) = TURN.sin_cos();
        // To the right, up, and towards the one who looks.
        let seen = |[x, y, z]: Point| [y * sin - x * cos, z, x * sin + y * cos];
        let places = self.points.iter().zip(&self.normals).map(|(point, way)| {
            let [x, y, near] = seen(*point);
            let across = wide as f32 / 2. + x * scale;
            let down = tall as f32 / 2. - (y - TALLEST / 2.) * scale;
            ([across, down, near], light(seen(*way)))
        });
        let places: Vec<_> = places.collect();
        let mut nearest = vec![f32::MIN; wide * tall];
        let mut lights = vec![0.; wide * tall];
        for corners in &self.triangles {
            let [a, b, c] = corners.map(|at| places[usize::from(at)]);
            let side = |from: Point, to: Point, [x, y]: [f32; 2]| {
                (to[0] - from[0]) * (y - from[1]) - (to[1] - from[1]) * (x - from[0])
            };
            let area = side(a.0, b.0, [c.0[0], c.0[1]]);
            // What looks away is behind something else.
            if area >= 0. {
                continue;
            }
            let range = |i: usize, most: usize| {
                let all = [a.0[i], b.0[i], c.0[i]];
                let low = all.into_iter().fold(f32::MAX, f32::min).max(0.);
                let high = all.into_iter().fold(f32::MIN, f32::max).max(0.);
                low as usize..(high as usize + 1).min(most)
            };
            for y in range(1, tall) {
                for x in range(0, wide) {
                    let dot = [x as f32 + 0.5, y as f32 + 0.5];
                    let parts = [(b, c), (c, a), (a, b)].map(|(from, to)| side(from.0, to.0, dot));
                    let parts = parts.map(|part| part / area);
                    // A bit more than the triangle, so that there is no hole between two of them.
                    if parts.iter().any(|part| *part < -1e-4) {
                        continue;
                    }
                    let near = a.0[2] * parts[0] + b.0[2] * parts[1] + c.0[2] * parts[2];
                    let at = y * wide + x;
                    if near > nearest[at] {
                        nearest[at] = near;
                        lights[at] = a.1 * parts[0] + b.1 * parts[1] + c.1 * parts[2];
                    }
                }
            }
        }
        [nearest, lights]
    }

    /// A small picture of it, as base64: for each dot how solid it is and how light. Most are empty, so a 0 is
    /// followed by how many of them there are. All have one scale, so that a wider one looks wider.
    pub fn picture(&self) -> String {
        let [nearest, lights] = self.seen();
        let wide = WIDE * FINER;
        let mut bytes: Vec<u8> = Vec::new();
        let mut empty = 0;
        for at in 0..WIDE * TALL {
            let first = (at / WIDE * wide + at % WIDE) * FINER;
            let dots = (0..FINER * FINER).map(|dot| first + dot / FINER * wide + dot % FINER);
            let own: Vec<_> = dots.filter(|dot| nearest[*dot] > f32::MIN).collect();
            if empty == 255 || empty > 0 && !own.is_empty() {
                bytes.extend([0, empty]);
                empty = 0;
            }
            if own.is_empty() {
                empty += 1;
                continue;
            }
            let count = own.len() as f32;
            let light = own.iter().map(|dot| lights[*dot]).sum::<f32>() / count;
            let solid = count / (FINER * FINER) as f32;
            bytes.extend([solid, light].map(|part| (part * 255.).round() as u8));
        }
        base64(&bytes)
    }
}

/// Of a small picture, as `dummy.ts` has them.
const WIDE: usize = 160;
const TALL: usize = 280;
/// It is drawn this much larger, so that the edges get soft.
const FINER: usize = 3;
/// What fits into a picture, from the ground on.
const TALLEST: f32 = 132.;
/// How far it is turned, so that it does not look flat.
const TURN: f32 = 0.42;
/// How light the cloth is beside the skin.
const CLOTH: f32 = 0.8;

/// How light a surface is that looks this way, from 0 to 1. `model.ts` has the same. Most of it comes from the left
/// and above, a bit from the right, and a soft edge from behind.
fn light(way: Point) -> f32 {
    let open = dot(way, way).sqrt();
    let way = straight(way);
    let main = (dot(way, [-0.40, 0.56, 0.72]) * 0.5 + 0.5).max(0.);
    let fill = dot(way, [0.81, 0.05, 0.58]).max(0.);
    let edge = (1. - way[2].max(0.)).powi(3) * (way[1] * 0.5 + 0.5);
    let all = 0.14 + 0.66 * main.powi(3) + 0.12 * fill + 0.14 * edge;
    (all * open).clamp(0., 1.)
}

fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut text = String::with_capacity(bytes.len() * 4 / 3 + 4);
    for three in bytes.chunks(3) {
        let all = (0..3).fold(0, |all, i| {
            all << 8 | u32::from(three.get(i).copied().unwrap_or(0))
        });
        for i in 0..4 {
            let letter = LETTERS[(all >> (18 - 6 * i) & 63) as usize];
            text.push(if i > three.len() { '=' } else { letter.into() });
        }
    }
    text
}

impl Mesh<'_> {
    fn is_whole(&self) -> bool {
        let Self { points, triangles } = self;
        let mut corners = triangles.iter().flatten();
        points.iter().flatten().all(|number| number.abs() < 500.)
            && corners.all(|at| usize::from(*at) < points.len())
    }

    /// Its triangles by the first point in each place. Where two parts of the texture meet, a mesh has two.
    fn joined(&self) -> Vec<[u16; 3]> {
        let first = joined(self.points);
        let all = self.triangles.iter();
        all.map(|corners| corners.map(|at| first[usize::from(at)]))
            .filter(|[a, b, c]| a != b && b != c && a != c)
            .collect()
    }
}

/// From one point of a triangle to the next.
type Edge = [u16; 2];

/// The edges that only one triangle has, each thing that hangs together by itself.
fn open(triangles: &[[u16; 3]]) -> Vec<Vec<Edge>> {
    let edges = || {
        let all = triangles.iter();
        all.flat_map(|[a, b, c]| [[*a, *b], [*b, *c], [*c, *a]])
    };
    let known: HashSet<Edge> = edges().collect();
    let mut next: HashMap<u16, Vec<Edge>> = HashMap::new();
    let free = edges().filter(|[a, b]| !known.contains(&[*b, *a]));
    free.for_each(|edge| next.entry(edge[0]).or_default().push(edge));
    let mut starts: Vec<u16> = next.keys().copied().collect();
    starts.sort_unstable();
    let mut all = Vec::new();
    for start in starts {
        let (mut own, mut todo) = (Vec::new(), vec![start]);
        while let Some(at) = todo.pop() {
            for edge in next.remove(&at).unwrap_or_default() {
                own.push(edge);
                todo.push(edge[1]);
            }
        }
        if !own.is_empty() {
            all.push(own);
        }
    }
    all
}

fn length(way: Point) -> f32 {
    dot(way, way).sqrt()
}

/// How long all of these are together.
fn around(edges: &[Edge], points: &[Point]) -> f32 {
    let [a, b] = [0, 1].map(|end| move |edge: &Edge| points[usize::from(edge[end])]);
    edges
        .iter()
        .map(|edge| length(minus(a(edge), b(edge))))
        .sum()
}

/// Of all edges, the longer ones more.
fn middle(edges: &[Edge], points: &[Point]) -> Point {
    let (mut sum, mut all) = ([0.; 3], 0.);
    for edge in edges {
        let [a, b] = edge.map(|at| points[usize::from(at)]);
        let share = length(minus(a, b));
        all += share;
        AXES.iter()
            .for_each(|i| sum[*i] += f32::midpoint(a[*i], b[*i]) * share);
    }
    sum.map(|n| n / all.max(1e-9))
}

/// The nearest place on these edges. A corner is taken if it is about as near, so that no gap is left.
fn on(edges: &[Edge], points: &[Point], place: Point) -> Point {
    let far = |one: &Point| length(minus(*one, place));
    let least = |all: &mut dyn Iterator<Item = Point>| all.min_by(|a, b| far(a).total_cmp(&far(b)));
    let corner = least(&mut edges.iter().flatten().map(|at| points[usize::from(*at)]));
    let between = least(&mut edges.iter().map(|edge| {
        let [a, b] = edge.map(|at| points[usize::from(at)]);
        let way = minus(b, a);
        let share = (dot(way, minus(place, a)) / dot(way, way).max(1e-9)).clamp(0., 1.);
        AXES.map(|i| a[i] + way[i] * share)
    }));
    let (corner, between) = (corner.unwrap_or(place), between.unwrap_or(place));
    if far(&corner) < far(&between) + 0.3 {
        corner
    } else {
        between
    }
}

/// A hand, a foot or a head with its edge on that of the body, and closed everywhere else. Takes the ends of the
/// body that it has. `None` if it does not fit, or if it is not only where such a part can be.
fn placed(
    part: Mesh,
    ends: &mut Vec<Vec<Edge>>,
    body: &[Point],
    h: f32,
) -> Option<(Vec<Point>, Vec<[u16; 3]>)> {
    /// How far the two may be from each other.
    const FAR: f32 = 1.6;
    let mut triangles = part.joined();
    let own = open(&triangles);
    let neck = ends.first().filter(|end| middle(end, body)[2] > 850. * h);
    // A head can have its own middle, and then only its edge says where it belongs.
    let moves = own.iter().filter_map(|edges| {
        let way = minus(middle(neck?, body), middle(edges, part.points));
        (way[0].abs() < 2.).then_some(way)
    });
    let (mut points, fits) = [[0.; 3]].into_iter().chain(moves).find_map(|way| {
        let points = part
            .points
            .iter()
            .map(|point| AXES.map(|i| point[i] + way[i]));
        let points: Vec<Point> = points.collect();
        let is_near = |from: &[Edge], of: &[Point], to: &[Edge], on_them: &[Point]| {
            let mut all = from.iter().flatten().map(|at| of[usize::from(*at)]);
            all.all(|place| length(minus(on(to, on_them, place), place)) < FAR)
        };
        let mut fits = Vec::new();
        for (end, edges) in ends.iter().enumerate() {
            let found = own.iter().position(|own| {
                is_near(own, &points, edges, body) && is_near(edges, body, own, &points)
            });
            fits.extend(found.map(|own| (end, own)));
        }
        (!fits.is_empty()).then_some((points, fits))
    })?;
    let used = || {
        triangles
            .iter()
            .flatten()
            .map(|at| points[usize::from(*at)])
    };
    let lowest = neck.map_or(f32::MAX, |end| {
        let all = end.iter().flatten().map(|at| body[usize::from(*at)][2]);
        all.fold(f32::MAX, f32::min) - 15. * h
    });
    let is_there = |[x, _, z]: Point| x.abs() > 150. * h || z < 200. * h || z > lowest;
    if !used().all(is_there) {
        return None;
    }
    for (end, edges) in &fits {
        for at in own[*edges].iter().flatten().map(|at| usize::from(*at)) {
            points[at] = on(&ends[*end], body, points[at]);
        }
    }
    // Such as the eyes, which are meshes of their own.
    for (i, edges) in own.iter().enumerate() {
        if fits.iter().all(|(_, known)| *known != i) {
            let last = u16::try_from(points.len()).ok()?;
            points.push(middle(edges, &points));
            triangles.extend(edges.iter().map(|[a, b]| [*b, *a, last]));
        }
    }
    for (end, _) in fits.iter().rev() {
        ends.remove(*end);
    }
    Some((points, triangles))
}

/// How far each place around somebody is from them.
fn air(points: &[Point], triangles: &[[u16; 3]]) -> Option<Field> {
    const CELL: f32 = 1.5;
    let used = || {
        triangles
            .iter()
            .flatten()
            .map(|at| points[usize::from(*at)])
    };
    let low = AXES.map(|i| used().map(|p| p[i]).fold(f32::MAX, f32::min) - 12.);
    let high = AXES.map(|i| used().map(|p| p[i]).fold(f32::MIN, f32::max) + 12.);
    Some(Field::full(points, triangles, [low, high], CELL)?.softly())
}

/// How much light gets to a surface here that looks this way, from 0 to 1.
fn open_to(air: &Field, place: Point, way: Point) -> f32 {
    // Two more ways that are straight across to it.
    let side = if way[2].abs() < 0.7 {
        [0., 0., 1.]
    } else {
        [1., 0., 0.]
    };
    let one = straight(across([[0.; 3], way, side]));
    let two = across([[0.; 3], way, one]);
    let (mut sum, mut all) = (0., 0.);
    for n in 0..9 {
        let (up, out) = if n == 0 {
            (1., 0.)
        } else {
            (0.55_f32, 0.835_f32)
        };
        let (sin, cos) = (n as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
        let to = AXES.map(|i| way[i] * up + (one[i] * cos + two[i] * sin) * out);
        let free = [3., 5.5, 9.].into_iter().map(|far: f32| {
            let there = AXES.map(|i| place[i] + to[i] * far);
            air.at(there).map_or(1., |(own, _)| own / (far * up))
        });
        sum += free.fold(1., f32::min).max(0.) * up;
        all += up;
    }
    0.35 + 0.65 * sum / all
}

/// For each point the first one in its place.
fn joined(points: &[Point]) -> Vec<u16> {
    let mut places = HashMap::new();
    let place = |point: &Point| point.map(|n| (n * 500.).round() as i32);
    let all = (0..).zip(points);
    all.map(|(at, point)| *places.entry(place(point)).or_insert(at))
        .collect()
}

/// From the upper legs to the hips. All bodies have the same bones, so it ends at a fixed height, whatever they have
/// there. What is between the legs belongs to it, and if that hangs down far, nobody knows what it is.
fn hips(points: &[Point], trunk: &[[u16; 3]], h: f32) -> Option<Place> {
    let (mut between, mut together, mut tight) = (None, None, None);
    for n in (300..680).step_by(4) {
        for lines in loops(points, trunk, n as f32 * h) {
            let [left, right] = ends(&lines, 0).map(|x| x / h);
            let is_leg = right - left > 45. && (left + right).abs() > 60.;
            if !is_leg {
                between = between.or(Some(n));
            }
            if right > 60. && left < -60. {
                together = together.or(Some(n));
                // What only hangs between the legs is not as deep as the body.
                let middle = lines.iter().filter(|[a, b]| (a[0] < 0.) != (b[0] < 0.));
                let [back, front] = ends(&middle.copied().collect::<Vec<_>>(), 1);
                if front - back > 60. * h {
                    tight = tight.or(Some(n));
                }
            }
        }
    }
    let (between, together) = (between?, together?);
    let is_known = (420..650).contains(&together) && together - between < 80;
    is_known.then(|| Place {
        low: (between - 36) as f32 * h,
        high: 666. * h,
        rise: 0.6,
        tight: tight.unwrap_or(together) as f32 * h,
        h,
    })
}

/// From below the chest to below the arms.
fn chest(points: &[Point], is_arm: &[bool], h: f32, is_woman: bool) -> Option<Place> {
    let there = points.iter().zip(is_arm).filter(|(_, is_arm)| !**is_arm);
    let there = there.map(|(point, _)| point);
    let there = there.filter(|point| (650. ..930.).contains(&(point[2] / h)));
    let front = there.max_by(|a, b| a[1].total_cmp(&b[1]))?;
    Some(Place {
        // Men keep the muscles of their belly.
        low: (if is_woman { 730. } else { 790. } * h).min(front[2] - 60. * h),
        high: (890. * h).max(front[2] + 52. * h),
        rise: 0.,
        // The muscles of men are seen below it.
        tight: if is_woman { 0. } else { f32::MAX },
        h,
    })
}

/// The cloth around this place. The sizes are those of `into_cloth`, in thousandths of the height.
fn wrapped(
    now: &[Point],
    trunk: &[[u16; 3]],
    place: &Place,
    sizes: [f32; 3],
    cell: f32,
) -> Option<Field> {
    let sizes = sizes.map(|size| size * place.h);
    let [gap, small, _] = sizes;
    // The body goes on above and below, and its end there must not change the cloth.
    let more = gap + 3. * small;
    let heights: Range<f32> = place.low - more..place.high + more;
    let near = |at: &&u16| heights.contains(&now[usize::from(**at)][2]);
    let near = trunk
        .iter()
        .flatten()
        .filter(near)
        .map(|at| now[usize::from(*at)]);
    let edge = near.fold(
        [f32::MAX, f32::MIN, f32::MAX, f32::MIN],
        |edge, [x, y, _]| {
            [
                edge[0].min(x),
                edge[1].max(x),
                edge[2].min(y),
                edge[3].max(y),
            ]
        },
    );
    let more = gap + small + 3. * cell;
    let low = [edge[0] - more, edge[2] - more, heights.start];
    let high = [edge[1] + more, edge[3] + more, heights.end];
    let field = Field::of(now, trunk, [low, high], cell)?;
    Some(field.into_cloth(sizes, |height| height > place.tight))
}

/// Takes the mesh out there. It splits the triangles at the line, since large ones would leave a gap at the edge of
/// the cloth, and at the edge itself, so that the mesh can lie down below it.
fn cut(
    triangles: &mut Vec<[u16; 3]>,
    now: &mut Vec<Point>,
    ways: &mut Vec<Point>,
    is_arm: &mut Vec<bool>,
    is_gone: &mut Vec<bool>,
    place: &Place,
) -> Option<()> {
    for below in [0., BELOW] {
        let deep = now.iter().zip(&*is_arm).map(|(point, is_arm)| {
            let inside = -place.beyond(*point) / place.h - below;
            // An arm is beside the cloth and stays, whatever its height.
            if *is_arm && below > 0. {
                inside.min(-1.)
            } else {
                inside
            }
        });
        let deep: Vec<f32> = deep.collect();
        split(triangles, &deep, |[one, two], share| {
            let at = u16::try_from(now.len()).ok()?;
            now.push(between(now[one], now[two], share));
            ways.push(straight(between(ways[one], ways[two], share)));
            is_arm.push(is_arm[one] && is_arm[two]);
            is_gone.push(is_gone[one] || is_gone[two]);
            Some(at)
        })?;
        if below > 0. {
            // The new points are on the line, also beside an arm, and stay.
            for (is_gone, deep) in is_gone.iter_mut().zip(deep) {
                *is_gone |= deep > 0.;
            }
        }
    }
    Some(())
}

/// Only its outer side: what is hollow inside of the body would give it another one.
fn cloth(field: &Field, place: &Place) -> Option<[Sheet; 2]> {
    let [mut sheet, lids] = field.sheet(OUT, |point| place.beyond(point))?;
    sheet.triangles = without_small(&sheet.points, sheet.triangles, 0.5);
    (!sheet.triangles.is_empty()).then_some([sheet, lids])
}

/// The place that is this share of the way from one to the other.
fn between(from: Point, to: Point, share: f32) -> Point {
    AXES.map(|i| from[i] + (to[i] - from[i]) * share)
}

/// From 0 to 1, beginning and ending softly.
fn soft(share: f32) -> f32 {
    share * share * (3. - 2. * share)
}

/// What is left of the mesh at the edge goes under the cloth, and beside it the mesh comes nearer bit by bit, so that
/// there is no step. `own` gets the way out there, which goes over from that of the body, `ways`, to that of the cloth.
fn lay_below(
    now: &mut [Point],
    ways: &[Point],
    is_arm: &[bool],
    field: &Field,
    place: &Place,
    own: &mut Vec<Option<(Point, f32)>>,
) {
    let beside = BESIDE * place.h;
    let arms = now.iter().zip(is_arm).filter(|(_, is_arm)| **is_arm);
    let arms = arms.map(|(point, _)| *point);
    let arms: Vec<Point> = arms.filter(|point| place.beyond(*point) < beside).collect();
    own.resize(now.len(), None);
    for (at, point) in now.iter_mut().enumerate().filter(|(at, _)| !is_arm[*at]) {
        let beyond = place.beyond(*point);
        let share = soft((1. - beyond / beside).clamp(0., 1.));
        if let Some((far, way)) = field.at(*point).filter(|_| share > 0.) {
            // Most of it is below the cloth already, or meets it, and then it stays where the body has it.
            let over = far - far.clamp(-0.05, 0.1);
            // What is deep below the cloth stays there, as what a body has inside. Between the legs that begins sooner,
            // since the cloth goes from one to the other.
            let is_leg = place.rise > 0. && point[2] < f32::midpoint(place.low, place.high);
            let deep = if is_leg { 1.2 } else { 4. };
            let near = (over + deep) / (deep - 0.4);
            // An arm stays too, so what is beside it only goes below the cloth.
            let arm = arms.iter().map(|arm| length(minus(*arm, *point)));
            let free = arm.fold(f32::MAX, f32::min) / 4.;
            let share = share * near.clamp(0., 1.) * soft(free.clamp(0., 1.));
            let is_below = beyond < 0. && over > 0.;
            let moves = if is_below { 1. } else { share };
            AXES.iter()
                .for_each(|i| point[*i] -= way[*i] * over * moves);
            let body = own[at].map_or(ways[at], |(way, _)| way);
            own[at] = Some((straight(between(body, way, share)), 1.));
        }
    }
}

/// The triangles that somebody can see from outside. What is inside of the body and small parts of their own are not
/// there. `None` if nothing is left.
fn outside(now: &[Point], triangles: &[[u16; 3]], is_gone: &[bool]) -> Option<Vec<[u16; 3]>> {
    const CELL: f32 = 1.5;
    let used = || triangles.iter().flatten().map(|at| now[usize::from(*at)]);
    let low = AXES.map(|i| used().map(|p| p[i]).fold(f32::MAX, f32::min) - 2. * CELL);
    let high = AXES.map(|i| used().map(|p| p[i]).fold(f32::MIN, f32::max) + 2. * CELL);
    let body = Field::full(now, triangles, [low, high], CELL)?;
    let is_deep = |point: Point| {
        let around = (0..27).filter(|n| *n != 13);
        let mut around = around.map(|n| [n % 3, n / 3 % 3, n / 9].map(|i| i as f32 - 1.));
        around.all(|way| {
            let way = straight(way);
            body.is_in(AXES.map(|i| point[i] + way[i] * 1.8 * CELL))
        })
    };
    let is_deep: Vec<bool> = now.iter().map(|point| is_deep(*point)).collect();
    let skin = triangles.iter().copied();
    let skin = skin.filter(|corners| {
        let corners = corners.map(usize::from);
        !corners.iter().any(|at| is_gone[*at]) && !corners.iter().all(|at| is_deep[*at])
    });
    let skin = without_small(now, skin.collect(), 0.03);
    (!skin.is_empty()).then_some(skin)
}

/// Only what hangs together and is more than this share of all.
fn without_small(points: &[Point], mut all: Vec<[u16; 3]>, share: f32) -> Vec<[u16; 3]> {
    let mut of: Vec<usize> = (0..points.len()).collect();
    fn root(of: &mut [usize], mut at: usize) -> usize {
        while of[at] != at {
            of[at] = of[of[at]];
            at = of[at];
        }
        at
    }
    for corners in &all {
        let [a, b, c] = corners.map(|at| root(&mut of, at.into()));
        of[b] = a;
        let c = root(&mut of, c);
        of[c] = root(&mut of, a);
    }
    let mut sizes: HashMap<usize, f32> = HashMap::new();
    for corners in &all {
        let size = length(across(corners.map(|at| points[usize::from(at)])));
        *sizes.entry(root(&mut of, corners[0].into())).or_default() += size;
    }
    let least = sizes.values().sum::<f32>() * share;
    all.retain(|corners| sizes[&root(&mut of, corners[0].into())] > least);
    all
}

/// Across a triangle, as long as it is large.
fn across([a, b, c]: [Point; 3]) -> Point {
    let (ab, ac) = (minus(b, a), minus(c, a));
    AXES.map(|i| {
        let [j, k] = [(i + 1) % 3, (i + 2) % 3];
        ab[j] * ac[k] - ab[k] * ac[j]
    })
}

/// The way out at each point, from all triangles around its place.
fn normals(points: &[Point], triangles: &[[u16; 3]]) -> Vec<Point> {
    let first = joined(points);
    let mut all = vec![[0.; 3]; points.len()];
    for corners in triangles {
        let way = across(corners.map(|at| points[usize::from(at)]));
        for at in corners {
            let own = &mut all[usize::from(first[usize::from(*at)])];
            AXES.iter().for_each(|i| own[*i] += way[*i]);
        }
    }
    let all: Vec<Point> = all.into_iter().map(straight).collect();
    first.iter().map(|at| all[usize::from(*at)]).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cloth::solids::{ball, mesh, stick};

    /// What can be on a plain body of sticks and balls.
    #[derive(Clone, Copy, Default)]
    struct With {
        /// Something small at the chest, and something below the hips.
        small: bool,
        /// A narrow hole from below far into the body.
        hole: bool,
        /// A stick between the legs, this long.
        between: f32,
        /// Legs that never come together.
        apart: bool,
        /// Parts of their own, inside of the body and in front of it.
        parts: bool,
    }

    fn joined(a: f32, b: f32) -> f32 {
        let both = (4. - (a - b).abs()).max(0.);
        a.min(b) - both * both / 16.
    }

    /// Without its head, hands and feet.
    fn body(with: With) -> Sheet {
        let mut all = person(with);
        all.triangles
            .retain(|corners| part_of(&all.points, corners).is_none());
        alone(all)
    }

    /// Whether this belongs to the head, a hand or a foot.
    fn part_of(points: &[Point], corners: &[u16; 3]) -> Option<usize> {
        let of = |at: &u16| {
            let [x, _, z] = points[usize::from(*at)];
            let all = [z > 112., x.abs() > 18. && z < 62. && z > 9., z < 9.];
            all.iter().position(|is| *is)
        };
        corners.iter().find_map(of)
    }

    /// The head, the hands and the feet of somebody. The head has its own middle and is open at the eyes.
    fn parts() -> [Sheet; 3] {
        [0, 1, 2].map(|part| {
            let mut all = person(With::default());
            all.triangles
                .retain(|corners| part_of(&all.points, corners) == Some(part));
            if part == 0 {
                let is_eye = |at: &u16| {
                    let [x, y, z] = all.points[usize::from(*at)];
                    y > 0. && (x.abs() - 2.5).hypot(z - 123.) < 1.6
                };
                all.triangles.retain(|corners| !corners.iter().any(is_eye));
                all.points.iter_mut().for_each(|point| point[2] -= 120.);
            }
            alone(all)
        })
    }

    /// Only what is used counts, as in a real mesh.
    fn alone(mut all: Sheet) -> Sheet {
        let mut used = vec![false; all.points.len()];
        let corners = all.triangles.iter().flatten();
        corners.for_each(|at| used[usize::from(*at)] = true);
        let one = all.points[usize::from(all.triangles[0][0])];
        for (point, _) in all.points.iter_mut().zip(used).filter(|(_, used)| !used) {
            *point = one;
        }
        all
    }

    fn person(with: With) -> Sheet {
        person_of(with, 1.1)
    }

    /// The same with triangles of this size.
    fn person_of(with: With, cell: f32) -> Sheet {
        let far = |place: Point| {
            let [x, y, z] = place;
            let side = [x.abs(), y, z];
            let trunk = stick([x * 0.75, y, z], [[0., 0., 70.], [0., 0., 98.]], [9., 8.5]);
            let neck = stick(place, [[0., 0., 100.], [0., 0., 125.]], [4.5; 2]);
            let chest = ball(side, [5.5, 6., 92.], 5.5);
            let hip = if with.apart { 82. } else { 62. };
            let leg = stick(side, [[6.8, 0., hip], [6.5, 0., 0.]], [6.4, 3.]);
            let arm = stick(side, [[13., 0., 103.], [30., 0., 55.]], [3.4, 2.2]);
            let head = ball(place, [0., 1., 122.], 7.);
            let hand = ball(side, [32., 0., 50.], 3.5);
            let foot = stick(side, [[6.5, -2., 1.5], [7.5, 9., 0.]], [3., 2.5]);
            let rest = [neck, chest, arm, head, hand, foot];
            let mut all = rest.into_iter().fold(trunk, joined);
            all = if with.apart {
                all.max(84. - z).min(leg)
            } else {
                joined(all, leg)
            };
            if with.small {
                all = all.min(ball(side, [5.5, 11.8, 92.], 1.3));
                all = all.min(ball(place, [0., 3., 58.5], 1.6));
            }
            if with.between > 0. {
                let down = [0., 2., 60. - with.between];
                all = all.min(stick(place, [[0., 2., 62.], down], [1.3; 2]));
            }
            if with.parts {
                all = all.min(ball(place, [0., 11., 62.], 1.2));
                all = all.max(-ball(place, [0., 0., 68.], 4.));
                all = all.min(ball(place, [0., 0., 68.], 2.2));
            }
            if with.hole {
                all = all.max(-stick(place, [[0., 0., 50.], [0., 0., 78.]], [1.5; 2]));
            }
            all
        };
        mesh(far, [[-40., -16., -6.], [40., 18., 136.]], cell)
    }

    /// As sliders would have it: the chest farther out, and the hips wider.
    fn larger(points: &[Point], by: f32) -> Vec<Point> {
        let all = points.iter().map(|[x, y, z]| {
            let chest = soft((1. - (z - 92.).abs() / 9.).max(0.)) * f32::from(u8::from(*y > 2.));
            // The hands begin beside the hips, and no slider moves those.
            let hips = if x.abs() > 18. {
                0.
            } else {
                soft((1. - (z - 66.).abs() / 14.).max(0.))
            };
            [x * (1. + hips * by * 0.3), y * (1. + chest * by), *z]
        });
        all.collect()
    }

    fn of(sheet: &Sheet) -> Mesh<'_> {
        Mesh {
            points: &sheet.points,
            triangles: &sheet.triangles,
        }
    }

    fn figure(body: &Sheet, now: &[Point], is_woman: bool) -> Option<Figure> {
        Figure::of(of(body), now, &[], is_woman)
    }

    /// The places where somebody could look into it, but for the edges that are below the cloth.
    fn gaps(figure: &Figure) -> Vec<Point> {
        let mesh = Mesh {
            points: &figure.points,
            triangles: &figure.triangles,
        };
        let open = open(&mesh.joined()).concat();
        let all = open.iter().map(|[at, _]| figure.points[usize::from(*at)]);
        all.filter(|[x, _, z]| *z > 100. || *z < 45. || x.abs() > 16.)
            .collect()
    }

    fn highest(figure: &Figure) -> f32 {
        figure
            .points
            .iter()
            .map(|point| point[2])
            .fold(0., f32::max)
    }

    /// How far one figure is from another at these heights, and by how many degrees it looks another way there.
    fn beside(one: &Figure, two: &Figure, heights: Range<f32>) -> [f32; 2] {
        let all = one.points.iter().zip(&one.normals);
        let here = all.filter(|(point, _)| heights.contains(&point[2]) && point[0].abs() < 12.);
        here.step_by(3)
            .fold([0.; 2], |[far, turned], (point, normal)| {
                let others = two.points.iter().zip(&two.normals);
                let near = |other: &Point| dot(minus(*point, *other), minus(*point, *other));
                let (other, way) = others
                    .min_by(|(a, _), (b, _)| near(a).total_cmp(&near(b)))
                    .unwrap();
                let angle = dot(straight(*normal), straight(*way)).min(1.).acos();
                let angle = angle.to_degrees();
                [
                    far.max(dot(minus(*point, *other), straight(*way)).abs()),
                    turned.max(angle),
                ]
            })
    }

    #[test]
    fn small_things_are_never_seen_and_change_nothing() {
        let all = With {
            small: true,
            hole: true,
            between: 7.,
            parts: true,
            apart: false,
        };
        let (plain, with) = (body(With::default()), body(all));
        for (is_woman, by) in [(true, 0.), (true, 0.7), (false, 0.)] {
            let [plain, with] = [&plain, &with]
                .map(|body| figure(body, &larger(&body.points, by), is_woman).unwrap());
            let chest = beside(&with, &plain, 83.5..97.);
            let hips = beside(&with, &plain, 60. ..71.);
            assert!(
                chest[0] < 0.3 && chest[1] < 14.,
                "{is_woman} {by} {chest:?}"
            );
            assert!(hips[0] < 0.6 && hips[1] < 12., "{is_woman} {by} {hips:?}");
            // Nothing that is inside of the body goes out of here either, only the flat lid of the cloth.
            let inside =
                |point: &&Point| length(minus(**point, [0., 0., 68.])) < 5. && point[2] < 71.5;
            let found: Vec<_> = with.points.iter().filter(inside).collect();
            assert_eq!(found, [&[0.; 3]; 0], "{is_woman} {by}");
        }
    }

    /// How wide and how deep it is there, and how long a band around it, without the arms.
    fn around(points: &[Point], triangles: &[[u16; 3]], height: f32) -> [f32; 3] {
        let mut all: Vec<_> = loops(points, triangles, height).concat();
        all.retain(|line| line.iter().all(|at| at[0].abs() < 16.));
        // By how far it goes in many directions, as with what is thrown over it.
        const WAYS: u16 = 180;
        let goes = |turn: u16| {
            let (y, x) = (f32::from(turn) / f32::from(WAYS) * std::f32::consts::PI).sin_cos();
            let far = all.iter().flatten().map(|at| at[0] * x + at[1] * y);
            let [least, most] = far.fold([f32::MAX, f32::MIN], |[a, b], n| [a.min(n), b.max(n)]);
            most - least
        };
        let sum: f32 = (0..WAYS).map(goes).sum();
        let round = sum / f32::from(WAYS) * std::f32::consts::PI;
        [goes(0), goes(WAYS / 2), round]
    }

    /// The outline is that of the body: the same where nothing covers it, and at the cloth only as much wider as that
    /// is thick.
    #[test]
    fn it_has_the_width_depth_and_girth_of_the_body() {
        let body = body(With::default());
        for (is_woman, by) in [(true, 0.), (true, 0.5), (false, 0.), (false, 0.25)] {
            let now = larger(&body.points, by);
            let figure = figure(&body, &now, is_woman).unwrap();
            for height in (10..102).map(|n| n as f32 + 0.3) {
                let own = around(&now, &body.triangles, height);
                let seen = around(&figure.points, &figure.triangles, height);
                // The cloth is soft where the chest comes out most, so there is a bit less depth.
                let less = [0.015, 0.03, 0.015];
                let thick = [2. * OUT, 2. * OUT, 2. * OUT * std::f32::consts::PI];
                for i in AXES {
                    let more = (seen[i] - own[i]) / own[i];
                    let most = if height < 50. {
                        [0.001; 2]
                    } else {
                        [less[i], thick[i] / own[i] + 0.015]
                    };
                    assert!(
                        (-most[0]..=most[1]).contains(&more),
                        "{is_woman} {by} {height} {i} {more}"
                    );
                }
            }
        }
    }

    #[test]
    fn no_point_of_the_mesh_is_left_where_the_cloth_is() {
        let body = body(With::default());
        let now = larger(&body.points, 0.4);
        for is_woman in [true, false] {
            let figure = figure(&body, &now, is_woman).unwrap();
            let is_left = |point: &Point| figure.points.iter().any(|own| own == point);
            let here = |heights: Range<f32>| {
                let all = now.iter().filter(|point| point[0].abs() < 11.);
                all.filter(|point| heights.contains(&point[2]))
                    .filter(|point| is_left(point))
                    .count()
            };
            assert_eq!(here(60. ..71.), 0, "{is_woman}");
            // Men keep the muscles of their belly, which end here.
            let low = if is_woman { 85. } else { 86. };
            assert_eq!(here(low..96.5), 0, "{is_woman}");
            // Elsewhere it is the mesh itself.
            assert!(
                here(15. ..45.) > 500 && here(103. ..110.) > 50,
                "{is_woman}"
            );
        }
    }

    #[test]
    fn the_edge_at_the_legs_is_one_curve_and_never_high() {
        let place = Place {
            low: 50.,
            high: 70.,
            rise: 0.6,
            tight: 0.,
            h: 0.11,
        };
        let edge = |x: f32| {
            let below = place.beyond([x, 0., 50.]) * (1. + 0.6_f32 * 0.6).sqrt();
            below + 50.
        };
        let at = |n: i16| f32::from(n) / 10.;
        for x in (-250..250).map(at) {
            let straight = 50. + ((x.abs() - 4.4) * 0.6).clamp(0., 8.8);
            assert!((50. ..=straight + 1e-3).contains(&edge(x)), "{x}");
            let bend = edge(x - 0.1) + edge(x + 0.1) - 2. * edge(x);
            assert!(bend.abs() < 0.003, "{x} {bend}");
        }
        assert!(edge(25.) > 58.7);
    }

    #[test]
    fn large_triangles_end_where_the_cloth_covers_them() {
        let place = Place {
            low: 50.,
            high: 70.,
            rise: 0.,
            tight: 0.,
            h: 0.1,
        };
        // A wall from far below to the middle of the cloth, of two triangles.
        let mut now = vec![[0., 0., 30.], [10., 0., 30.], [10., 0., 60.], [0., 0., 60.]];
        let mut triangles = vec![[0, 1, 2], [0, 2, 3]];
        let (mut is_arm, mut is_gone) = (vec![false; 4], vec![false; 4]);
        let mut ways = vec![[0., 1., 0.]; 4];
        cut(
            &mut triangles,
            &mut now,
            &mut ways,
            &mut is_arm,
            &mut is_gone,
            &place,
        )
        .unwrap();
        let low = |corners: &&[u16; 3]| corners.iter().all(|at| now[usize::from(*at)][2] < 51.01);
        let high = |corners: &&[u16; 3]| corners.iter().all(|at| now[usize::from(*at)][2] > 50.99);
        let size = |all: Vec<&[u16; 3]>| -> f32 {
            let all = all
                .iter()
                .map(|corners| corners.map(|at| now[usize::from(at)]));
            // All of them still look the same way.
            all.map(|corners| -across(corners)[1] / 2.).sum()
        };
        let [low, high] = [
            size(triangles.iter().filter(low).collect()),
            size(triangles.iter().filter(high).collect()),
        ];
        assert!(
            (low - 210.).abs() < 0.1 && (high - 90.).abs() < 0.1,
            "{low} {high}"
        );
    }

    #[test]
    fn a_body_of_large_triangles_has_no_holes() {
        let mut body = person_of(With::default(), 2.7);
        body.triangles
            .retain(|corners| part_of(&body.points, corners).is_none());
        let body = alone(body);
        for (is_woman, by) in [(true, 0.), (true, 0.6), (false, 0.3)] {
            let now = larger(&body.points, by);
            let figure = figure(&body, &now, is_woman).unwrap();
            let [nearest, _] = figure.seen();
            let (wide, tall) = (WIDE * FINER, TALL * FINER);
            let scale = tall as f32 * 0.96 / TALLEST;
            let holes = (0..wide * tall).filter(|at| {
                let x = ((at % wide) as f32 - wide as f32 / 2.) / scale;
                let z = TALLEST / 2. - ((at / wide) as f32 - tall as f32 / 2.) / scale;
                // The middle of the trunk, and that of each leg.
                let is_trunk = (64. ..100.).contains(&z) && x.abs() < 7.;
                let is_leg = (20. ..70.).contains(&z) && (5. ..6.5).contains(&x.abs());
                (is_trunk || is_leg) && nearest[*at] == f32::MIN
            });
            assert_eq!(holes.count(), 0, "{is_woman} {by}");
        }
    }

    #[test]
    fn a_person_is_whole_and_closed_everywhere() {
        let (body, parts) = (body(With::default()), parts());
        let now = larger(&body.points, 0.4);
        let all = parts.each_ref().map(of);
        let whole = Figure::of(of(&body), &now, &all, true).unwrap();
        assert!(highest(&whole) > 128.);
        assert_eq!(gaps(&whole), [[0.; 3]; 0]);
        // Nobody sees where the parts meet: both have the same way out there.
        let mut ways: HashMap<[i32; 3], Point> = HashMap::new();
        for (point, way) in whole.points.iter().zip(&whole.normals) {
            if point[2] > 105. || point[2] < 40. {
                let way = straight(*way);
                let known = ways.entry(point.map(|n| (n * 500.).round() as i32));
                assert!(dot(*known.or_insert(way), way) > 0.99, "{point:?}");
            }
        }
        // Without them it is closed too, and so it is where one does not fit.
        let plain = Figure::of(of(&body), &now, &[], true).unwrap();
        assert!(highest(&plain) < 113.);
        assert_eq!(gaps(&plain), [[0.; 3]; 0]);
        let mut far = parts;
        far[1].points.iter_mut().for_each(|point| point[1] += 6.);
        let without = Figure::of(of(&body), &now, &far.each_ref().map(of), true).unwrap();
        assert_eq!(gaps(&without), [[0.; 3]; 0]);
        assert!(highest(&without) > 128. && without.points.len() < whole.points.len());
        // A part with something where the cloth belongs is not such a part.
        let [head, ..] = &mut far;
        head.points.push([0., 5., -60.]);
        let last = head.points.len() as u16 - 1;
        let [a, b, _] = head.triangles[0];
        head.triangles.push([a, b, last]);
        let without = Figure::of(of(&body), &now, &far.each_ref().map(of), true).unwrap();
        assert!(highest(&without) < 113.);
    }

    #[test]
    fn folds_are_darker_and_a_wider_one_looks_wider() {
        let body = body(With::default());
        let [usual, wide] = [0., 0.6].map(|by| {
            let now = larger(&body.points, by);
            figure(&body, &now, true).unwrap()
        });
        let light = |is: fn(&Point) -> bool| {
            let all = usual.points.iter().zip(&usual.normals);
            let all = all.filter(|(point, _)| (35. ..45.).contains(&point[2]) && is(point));
            let all: Vec<f32> = all.map(|(_, way)| length(*way)).collect();
            all.iter().sum::<f32>() / all.len() as f32
        };
        let (between, outside) = (light(|p| p[0].abs() < 3.), light(|p| p[0].abs() > 9.));
        assert!(
            between < outside - 0.1 && outside <= 1.,
            "{between} {outside}"
        );
        // Each dot has its place, and the empty ones at the end are not said.
        let dots = |figure: &Figure| {
            let text = figure.picture();
            let letters = text.trim_end_matches('=').bytes();
            letters.count() * 3 / 4 / 2
        };
        assert!(dots(&wide) > dots(&usual) + 100);
        let [points, normals, triangles] = usual.model();
        assert_eq!(points.len(), normals.len());
        assert_eq!(triangles.len(), usual.triangles.len() * 8);
    }

    /// Whoever reads the points of a body could show them without the cloth. So only these do, none of them writes
    /// anything, and a page gets a figure from nowhere else.
    #[test]
    fn there_is_no_other_way_to_a_window() {
        const READERS: [&str; 4] = ["catalog.rs", "drawn.rs", "nif.rs", "size.rs"];
        const WRITES: [&str; 6] = [
            "Serialize",
            "json",
            "base64",
            "print",
            "fs::write",
            "to_le_bytes",
        ];
        let tools = concat!(env!("CARGO_MANIFEST_DIR"), "/..");
        let mut readers = 0;
        for folder in ["looks", "outfits"] {
            for file in std::fs::read_dir(format!("{tools}/{folder}/src")).unwrap() {
                let file = file.unwrap();
                let (name, text) = (
                    file.file_name(),
                    std::fs::read_to_string(file.path()).unwrap(),
                );
                // The tests of a file may do what they want. Git on Windows ends lines with \r\n.
                let text = text.replace('\r', "");
                let text = text.split("#[cfg(test)]\nmod tests").next().unwrap();
                let name = name.to_str().unwrap();
                if name == "figure.rs"
                    || !["surface(", "Surface"]
                        .iter()
                        .any(|word| text.contains(word))
                {
                    continue;
                }
                assert!(
                    READERS.contains(&name),
                    "{folder}/{name} reads the points of a body"
                );
                let writes = WRITES.iter().find(|word| text.contains(**word));
                assert_eq!(writes, None, "{folder}/{name}");
                readers += 1;
            }
        }
        assert_eq!(readers, 5);
    }

    #[test]
    fn writes_base64() {
        for (bytes, text) in [
            (&b"a"[..], "YQ=="),
            (b"ab", "YWI="),
            (b"abc", "YWJj"),
            (b"", ""),
        ] {
            assert_eq!(base64(bytes), text);
        }
    }

    #[test]
    fn what_it_cannot_cover_is_not_shown() {
        let plain = With::default();
        for with in [
            With {
                between: 22.,
                ..plain
            },
            With {
                apart: true,
                ..plain
            },
        ] {
            let body = body(with);
            assert!(figure(&body, &body.points, true).is_none());
        }
        let mut body = body(plain);
        let now = body.points.clone();
        assert!(figure(&body, &now[1..], true).is_none());
        for wrong in [f32::NAN, f32::INFINITY, 1e9] {
            let mut now = now.clone();
            now[7][1] = wrong;
            assert!(figure(&body, &now, true).is_none());
        }
        // A preset that pulls the covered parts far away.
        let far = now
            .iter()
            .map(|[x, y, z]| [*x, *y, if *z > 50. { z + 60. } else { *z }]);
        assert!(figure(&body, &far.collect::<Vec<_>>(), true).is_none());
        // One that has nothing where its mod has underwear.
        let mut cut = self::body(With::default());
        let Sheet {
            points, triangles, ..
        } = &mut cut;
        triangles.retain(|corners| {
            let [x, _, z] = points[usize::from(corners[0])];
            x.abs() > 18. || !(56. ..75.).contains(&z)
        });
        assert!(figure(&cut, &cut.points, true).is_none());
        body.triangles.push([0, 1, u16::MAX]);
        assert!(figure(&body, &now, true).is_none());
        assert!(figure(&Sheet::default(), &[], true).is_none());
    }
}
