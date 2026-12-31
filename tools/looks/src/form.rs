//! Where the parts of a body are, and how wide they are at each height, for a plain dummy. The outfit builder
//! uses this file too, so it needs nothing else of this program.
use std::collections::HashMap;

pub type Point = [f32; 3];

/// Around a trunk, a leg or an arm at one height, in thousandths of the height of the body: how high it is, where
/// its middle is from left to right and from back to front, and how far it goes from there to each side.
/// The first side is the left of the one who looks at it from the front, and the next one is in front.
pub type Ring = Vec<i16>;
/// The trunk, the right leg and the right arm, each from the top. The other two are the same. The window draws a
/// plain dummy from them, as a shop has it, and never the body itself.
pub type Form = [Vec<Ring>; 3];
/// How far it is from one ring to the next.
const STEP: f32 = 0.025;
/// Nothing of a body is farther out than that, in thousandths of its height. A damaged preset can pull a point
/// anywhere, and the window would need very long to draw that.
const FAR: i16 = 400;
/// How many sides a ring has.
const SIDES: usize = 16;

/// A body that can be cut at each height.
pub struct Cuts {
    low: f32,
    height: f32,
    /// The corners of each triangle. Where two parts of the texture meet, a mesh has two points in one place, and
    /// here they are one.
    joined: Vec<[u16; 3]>,
}

/// What hangs together in a cut, as the edges and the points where it goes through them.
type Line = Vec<[f32; 2]>;

impl Cuts {
    /// `None` if there is no body, or a corner that is not there.
    pub fn of(points: &[Point], triangles: &[[u16; 3]]) -> Option<Self> {
        let heights = || points.iter().map(|point| point[2]);
        let low = heights().fold(f32::MAX, f32::min);
        let height = heights().fold(f32::MIN, f32::max) - low;
        if height.is_nan() || height <= 0. {
            return None;
        }
        let mut places = HashMap::new();
        let first: Vec<u16> = (0..)
            .zip(points)
            .map(|(at, point)| {
                *places
                    .entry(point.map(|n| (n * 500.).round() as i32))
                    .or_insert(at)
            })
            .collect();
        let one = |corners: &[u16; 3]| {
            let [a, b, c] = corners.map(|at| first.get(usize::from(at)).copied());
            Some([a?, b?, c?])
        };
        Some(Self {
            low,
            height,
            joined: triangles.iter().map(one).collect::<Option<_>>()?,
        })
    }

    /// The body with its points at these places. `None` if something of it is missing.
    pub fn form(&self, points: &[Point]) -> Option<Form> {
        let count = (1. / STEP) as usize;
        let mut cuts = vec![Vec::new(); count];
        let up = |at: u16| (points[usize::from(at)][2] - self.low) / self.height / STEP;
        for corners in &self.joined {
            let ups = corners.map(up);
            let from = ups.iter().copied().fold(f32::MAX, f32::min);
            let to = ups.iter().copied().fold(f32::MIN, f32::max);
            for (at, cut) in cuts.iter_mut().enumerate().skip(from.max(0.) as usize) {
                let at = at as f32;
                if at > to {
                    break;
                }
                let sides = [[0, 1], [1, 2], [2, 0]];
                let mut through = sides
                    .into_iter()
                    .filter(|[a, b]| (ups[*a] < at) != (ups[*b] < at));
                if let (Some(one), Some(two)) = (through.next(), through.next()) {
                    cut.push([one, two].map(|side| {
                        let [a, b] = side.map(|end| corners[end]);
                        [a.min(b), a.max(b)]
                    }));
                }
            }
        }
        let mut form = Form::default();
        for (at, cut) in cuts.iter().enumerate().rev() {
            let place = |[a, b]: [u16; 2]| {
                let share = (at as f32 - up(a)) / (up(b) - up(a));
                let [a, b] = [a, b].map(|end| points[usize::from(end)]);
                [0, 1].map(|i| (a[i] + (b[i] - a[i]) * share) / self.height * 1000.)
            };
            for (all, line) in form.iter_mut().zip(parts(lines(cut, place))) {
                all.extend(line.and_then(|line| ring(at as f32 * STEP * 1000., line)));
            }
        }
        let is_near = |ring: &Ring| ring[1..].iter().all(|n| (-FAR..=FAR).contains(n));
        let is_whole = |rings: &Vec<Ring>| rings.len() > 3 && rings.iter().all(is_near);
        form.iter().all(is_whole).then_some(form)
    }
}

/// What hangs together in a cut.
fn lines(cut: &[[[u16; 2]; 2]], place: impl Fn([u16; 2]) -> [f32; 2]) -> Vec<Line> {
    let mut next: HashMap<[u16; 2], Vec<[u16; 2]>> = HashMap::new();
    for [a, b] in cut {
        next.entry(*a).or_default().push(*b);
        next.entry(*b).or_default().push(*a);
    }
    let mut lines = Vec::new();
    while let Some(first) = next.keys().next().copied() {
        let (mut line, mut todo) = (Vec::new(), vec![first]);
        while let Some(now) = todo.pop() {
            if let Some(others) = next.remove(&now) {
                line.push(place(now));
                todo.extend(others);
            }
        }
        lines.push(line);
    }
    lines
}

/// From the smallest to the largest number, from left to right or from back to front.
fn ends(line: &Line, i: usize) -> [f32; 2] {
    let numbers = || line.iter().map(|at| at[i]);
    [
        numbers().fold(f32::MAX, f32::min),
        numbers().fold(f32::MIN, f32::max),
    ]
}

/// The trunk, the right leg and the right arm at one height, as far as they are there.
fn parts(lines: Vec<Line>) -> [Option<Line>; 3] {
    let wide = |line: &Line| ends(line, 0)[1] - ends(line, 0)[0];
    let middle = |line: &Line| ends(line, 0).iter().sum::<f32>() / 2.;
    let around = |line: &Line| wide(line) + ends(line, 1)[1] - ends(line, 1)[0];
    let is_trunk = |line: &Line| middle(line).abs() < wide(line) * 0.2;
    // What is smaller is inside of the body, or a damage.
    let is_part = |line: &Line| around(line) > 40. && (is_trunk(line) || middle(line) > 0.);
    let mut lines: Vec<_> = lines.into_iter().filter(is_part).collect();
    lines.sort_by(|a, b| around(b).total_cmp(&around(a)));
    let mut lines = lines.into_iter();
    let Some(first) = lines.next() else {
        return [None, None, None];
    };
    // A large chest can be wider than the place of the arms, so only what is as far in front as the arm counts.
    let is_beside = |line: &Line| {
        let [back, front] = ends(line, 1);
        let mut there = first.iter().filter(|at| at[1] >= back && at[1] <= front);
        middle(line) > 0. && there.all(|at| at[0] < middle(line))
    };
    let farthest = |a: &Line, b: &Line| middle(a).total_cmp(&middle(b));
    let arm = lines.filter(is_beside).max_by(farthest);
    if is_trunk(&first) {
        [Some(first), None, arm]
    } else {
        [None, Some(first), arm]
    }
}

/// As cloth would lie around it, so that nothing small is seen.
fn ring(up: f32, mut line: Line) -> Option<Ring> {
    line.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    // Between both ends, which is always inside. Shoulders end far behind, and a side has to go to that corner.
    let (first, last) = (line.first()?, line.last()?);
    let middle = [0, 1].map(|i| f32::midpoint(first[i], last[i]));
    let turn = |a: [f32; 2], b: [f32; 2], c: [f32; 2]| {
        (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
    };
    let mut cloth: Vec<[f32; 2]> = Vec::new();
    for way in [line.clone(), line.into_iter().rev().collect()] {
        let start = cloth.len();
        for at in way {
            while cloth.len() > start + 1
                && turn(cloth[cloth.len() - 2], cloth[cloth.len() - 1], at) <= 0.
            {
                cloth.pop();
            }
            cloth.push(at);
        }
        cloth.pop();
    }
    let far = |side: usize| {
        let angle = side as f32 / SIDES as f32 * std::f32::consts::TAU;
        let to = [angle.cos(), angle.sin()];
        // The way from the middle to this side goes through one edge of the cloth.
        let edges = (0..cloth.len()).filter_map(|at| {
            let [a, b] = [cloth[at], cloth[(at + 1) % cloth.len()]]
                .map(|p| [p[0] - middle[0], p[1] - middle[1]]);
            let edge = [b[0] - a[0], b[1] - a[1]];
            let across = to[0] * edge[1] - to[1] * edge[0];
            let far = (a[0] * edge[1] - a[1] * edge[0]) / across;
            let share = (a[0] * to[1] - a[1] * to[0]) / across;
            (across != 0. && (-0.001..=1.001).contains(&share)).then_some(far)
        });
        edges.max_by(f32::total_cmp).filter(|far| *far >= 0.)
    };
    let sides = (0..SIDES).map(far).collect::<Option<Vec<_>>>()?;
    let all = [up, middle[0], middle[1]].into_iter().chain(sides);
    Some(all.map(|number| number.round() as i16).collect())
}

/// The parts of a body that stands as in all meshes of the game: upright, with the arms a little out, and
/// its face to the front. As shares of its height, measured on the bodies of the game, of CBBE and 3BA.
pub struct Parts {
    low: f32,
    height: f32,
    /// From front to back, the middle of the trunk at each height.
    middle: Vec<f32>,
}

const STEPS: usize = 24;

impl Parts {
    pub fn of(points: &[Point]) -> Option<Self> {
        let heights = || points.iter().map(|point| point[2]);
        let low = heights().fold(f32::MAX, f32::min);
        let height = heights().fold(f32::MIN, f32::max) - low;
        if height.is_nan() || height <= 0. {
            return None;
        }
        let mut parts = Self {
            low,
            height,
            middle: vec![0.; STEPS],
        };
        let mut edges = vec![[f32::MAX, f32::MIN]; STEPS];
        for point in points {
            if !parts.is_arm(*point) {
                let [front, back] = &mut edges[parts.step(*point)];
                *front = front.min(point[1]);
                *back = back.max(point[1]);
            }
        }
        for (middle, [front, back]) in parts.middle.iter_mut().zip(edges) {
            *middle = if front <= back {
                f32::midpoint(front, back)
            } else {
                0.
            };
        }
        Some(parts)
    }

    /// From 0 at the feet to 1 at the neck.
    pub fn up(&self, point: Point) -> f32 {
        (point[2] - self.low) / self.height
    }

    fn step(&self, point: Point) -> usize {
        ((self.up(point) * STEPS as f32) as usize).min(STEPS - 1)
    }

    pub fn is_arm(&self, point: Point) -> bool {
        let (up, side) = (self.up(point), point[0].abs() / self.height);
        // Some bodies have their feet, so their wrists are beside the hips.
        let from = match up {
            _ if up > 0.7 => 0.12,
            _ if up > 0.55 => 0.165,
            _ => 0.2,
        };
        up > 0.4 && side > from
    }

    pub fn at(&self, point: Point) -> &'static str {
        let up = self.up(point);
        let is_behind = point[1] < self.middle[self.step(point)];
        match up {
            _ if self.is_arm(point) => "arms",
            _ if up < 0.5 || is_behind && up < 0.6 => "legs",
            _ if up > 0.95 => "neck",
            _ if is_behind => "back",
            _ if up < 0.73 => "belly",
            _ => "chest",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Not a body, only a box: from left to right, from back to front, and from below to above.
    type Side = [f32; 2];
    fn boxes(all: &[[Side; 3]]) -> (Vec<Point>, Vec<[u16; 3]>) {
        let corner = |[x, y, z]: [Side; 3], at: usize| [x[at & 1], y[at >> 1 & 1], z[at >> 2]];
        let points = all.iter().flat_map(|one| (0..8).map(|at| corner(*one, at)));
        let around = [[0, 1, 4], [1, 5, 4], [1, 3, 5], [3, 7, 5]];
        let more = [[3, 2, 7], [2, 6, 7], [2, 0, 6], [0, 4, 6]];
        let sides = around.into_iter().chain(more);
        let sides = sides.flat_map(|side| (0..all.len()).map(move |n| side.map(|at| at + n * 8)));
        let sides = sides.map(|side| side.map(|at| at as u16));
        (points.collect(), sides.collect())
    }
    const TRUNK: [Side; 3] = [[-10., 10.], [-10., 10.], [51., 100.]];
    const LEG: [Side; 3] = [[3., 13.], [-6., 10.], [0., 51.]];
    const ARM: [Side; 3] = [[20., 30.], [-5., 5.], [61., 96.]];

    fn form(all: &[[Side; 3]]) -> Option<Form> {
        let (points, triangles) = boxes(all);
        Cuts::of(&points, &triangles)?.form(&points)
    }

    #[test]
    fn a_form_has_the_outline_of_each_part() {
        let form = form(&[TRUNK, LEG, ARM]).unwrap();
        let ends = |rings: &[Ring]| [rings[0][0], rings[rings.len() - 1][0]];
        let expected = [[975, 525], [500, 25], [950, 625]];
        assert_eq!(form.each_ref().map(|rings| ends(rings)), expected);
        // To the right, to the front, to the left and to the back. Between them it goes to the corners.
        let four = |ring: &Ring| [3, 5, 7, 11, 15].map(|at| ring[at]);
        assert_eq!(
            (form[0][3][1..3].to_vec(), four(&form[0][3])),
            (vec![0, 0], [100, 141, 100, 100, 100])
        );
        assert_eq!(
            (form[1][3][1..3].to_vec(), four(&form[1][3])),
            (vec![80, 20], [50, 71, 80, 50, 80])
        );
        assert_eq!(
            (form[2][3][1..3].to_vec(), four(&form[2][3])),
            (vec![250, 0], [50, 71, 50, 50, 50])
        );
    }

    #[test]
    fn an_arm_is_found_beside_a_large_chest_and_beside_the_hips() {
        // It is in front of the arms and wider than the place where they are.
        let chest = [[-28., 28.], [6., 30.], [70., 85.]];
        let low = [ARM[0], ARM[1], [40., 96.]];
        let plain = form(&[TRUNK, LEG, low]).unwrap();
        let large = form(&[TRUNK, LEG, low, chest]).unwrap();
        assert_eq!(plain[2].len(), 22);
        assert_eq!(plain[2], large[2]);
        assert_eq!(plain[1], large[1]);
    }

    #[test]
    fn a_body_without_a_part_or_with_a_damage_has_no_form() {
        for all in [[TRUNK, LEG], [TRUNK, ARM], [LEG, ARM]] {
            assert_eq!(form(&all), None);
        }
        let (points, mut triangles) = boxes(&[TRUNK, LEG, ARM]);
        let cuts = Cuts::of(&points, &triangles).unwrap();
        triangles[0][0] = 99;
        assert!(Cuts::of(&points, &triangles).is_none());
        // One point of the trunk is far in front, as with a damaged preset.
        let mut far = points.clone();
        far[2][1] = 200.;
        assert_eq!(cuts.form(&far), None);
        far[2][1] = 20.;
        assert!(cuts.form(&far).is_some());
    }

    #[test]
    fn a_seam_in_the_mesh_does_not_cut_a_part_in_two() {
        let (mut points, mut triangles) = boxes(&[TRUNK, LEG, ARM]);
        let whole = form(&[TRUNK, LEG, ARM]);
        // Each triangle gets points of its own, nearly in the same places.
        for corners in &mut triangles {
            for at in corners {
                points.push(points[usize::from(*at)].map(|n| n + 0.0001));
                *at = points.len() as u16 - 1;
            }
        }
        assert_eq!(Cuts::of(&points, &triangles).unwrap().form(&points), whole);
    }

    #[test]
    fn wrists_beside_the_hips_are_arms() {
        let (points, _) = boxes(&[TRUNK, LEG, ARM]);
        let parts = Parts::of(&points).unwrap();
        assert!(parts.is_arm([24., 0., 53.]));
        assert!(!parts.is_arm([17., 0., 53.]));
    }
}
