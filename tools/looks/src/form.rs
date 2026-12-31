//! Where the parts of a body are, and how wide its trunk is, for a plain dummy. The outfit builder uses this
//! file too, so it needs nothing else of this program.
pub type Point = [f32; 3];

/// How many rings a figure has, and between which heights they are: from the neck to the hips. The window
/// draws a plain dummy from them, as a tailor has it, and never the body itself.
pub const RINGS: usize = 18;
const TOP: f32 = 0.96;
const BOTTOM: f32 = 0.47;
/// In thousandths of the height of the body: half of its width, its front and its back.
pub type Ring = [i16; 3];

/// How wide and how deep the trunk is at each height, from the top. What is an arm is known from the
/// `usual` points, so that a wide hip does not become one. `None` if something is missing.
pub fn form(usual: &[Point], points: &[Point], triangles: &[[u16; 3]]) -> Option<Vec<Ring>> {
    let parts = Parts::of(usual)?;
    let ring_of = |point: &Point| (TOP - parts.up(*point)) / (TOP - BOTTOM) * (RINGS - 1) as f32;
    let mut rings = [[0., f32::MIN, f32::MAX]; RINGS];
    for corners in triangles {
        let at = corners.map(usize::from);
        if at.iter().any(|at| parts.is_arm(usual[*at])) {
            continue;
        }
        for side in [[0, 1], [1, 2], [2, 0]] {
            let [a, b] = side.map(|end| &points[at[end]]);
            let [from, to] = [ring_of(a), ring_of(b)];
            // Each ring that this side of the triangle goes through.
            let first = from.min(to).ceil().max(0.) as usize;
            for (at, ring) in rings.iter_mut().enumerate().skip(first) {
                let at = at as f32;
                if at > from.max(to) {
                    break;
                }
                let share = if from == to {
                    0.
                } else {
                    (at - from) / (to - from)
                };
                let [x, y] = [0, 1].map(|i| a[i] + (b[i] - a[i]) * share);
                let [wide, front, back] = ring;
                (*wide, *front, *back) = (wide.max(x.abs()), front.max(y), back.min(y));
            }
        }
    }
    let is_whole = |[wide, front, back]: &[f32; 3]| *wide > 0. && front > back;
    let share = |number: f32| (number / parts.height * 1000.).round() as i16;
    let rings = rings.iter().all(is_whole).then_some(rings)?;
    Some(rings.map(|ring| ring.map(share)).to_vec())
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
