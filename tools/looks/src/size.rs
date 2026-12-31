//! How a preset changes the body, as a few numbers. The names of presets rarely say that.
use crate::drawn::Parts;
use crate::files::{Files, below};
use crate::kinds::Build;
use crate::nif::{self, Moves, Point, Surface};
use crate::rules::Sex;
use crate::shapes::Slider;
use std::collections::{BTreeSet, HashMap};
use std::io;

/// The body that is installed, for somebody heavy.
pub struct Body {
    surface: Surface,
    morphs: HashMap<String, Moves>,
}

/// How many rings a figure has, and between which heights they are: from the neck to the hips. The window
/// draws a plain dummy from them, as a tailor has it, and never the body itself.
const RINGS: usize = 18;
const TOP: f32 = 0.96;
const BOTTOM: f32 = 0.47;
/// In thousandths of the height of the body: half of its width, its front and its back.
pub type Ring = [i16; 3];

impl Body {
    /// `None` without a body that has morphs, or if this cannot read it.
    pub fn read(files: &Files, sex: Sex) -> io::Result<Option<Self>> {
        let mesh = nif::body_of(sex == Sex::Female);
        let mut body = None;
        files.read_all(&BTreeSet::from([mesh]), |_, file| {
            let morphs = nif::read(file).and_then(|mesh| mesh.morphs);
            body = morphs.zip(nif::surface(file));
        })?;
        let Some((morphs, surface)) = body else {
            return Ok(None);
        };
        let mut moves = None;
        let morphs = BTreeSet::from([below("meshes", &morphs)]);
        files.read_all(&morphs, |_, file| moves = nif::moves(file))?;
        Ok(moves.map(|morphs| Self { surface, morphs }))
    }

    /// Its points with these sliders, between somebody slim and somebody heavy. `None` if they are for
    /// another body.
    fn with(&self, sliders: &[Slider]) -> Option<Vec<Point>> {
        let mut points = self.surface.points.clone();
        let mut is_known = sliders.is_empty();
        for slider in sliders {
            let Some(moves) = self.morphs.get(&slider.name.to_lowercase()) else {
                continue;
            };
            is_known = true;
            let share = f32::midpoint(slider.slim, slider.heavy);
            for (at, far) in moves {
                if let Some(point) = points.get_mut(usize::from(*at)) {
                    (0..3).for_each(|i| point[i] += far[i] * share);
                }
            }
        }
        is_known.then_some(points)
    }

    /// How wide and how deep the trunk is at each height, from the top. `None` if something is missing.
    pub fn form(&self, sliders: &[Slider]) -> Option<Vec<Ring>> {
        let points = self.with(sliders)?;
        let parts = Parts::of(&self.surface)?;
        let ring_of =
            |point: &Point| (TOP - parts.up(*point)) / (TOP - BOTTOM) * (RINGS - 1) as f32;
        let mut rings = [[0., f32::MIN, f32::MAX]; RINGS];
        for corners in &self.surface.triangles {
            let at = corners.map(usize::from);
            if at.iter().any(|at| parts.is_arm(self.surface.points[*at])) {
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
        let share = |number: f32| (number / parts.height() * 1000.).round() as i16;
        let rings = rings.iter().all(is_whole).then_some(rings)?;
        Some(rings.map(|ring| ring.map(share)).to_vec())
    }

    /// How much more there is of the body with these sliders, in percent of what it is now. `None` if
    /// they are for another body.
    pub fn more(&self, sliders: &[Slider]) -> Option<Build> {
        let points = self.with(sliders)?;
        let both = [&self.surface.points, &points];
        let more = |[usual, now]: [f32; 2]| (now / usual - 1.) * 100.;
        let size = more(both.map(|points| self.room(points)));
        let [chest, waist, hips] = [0, 1, 2].map(|at| {
            let around = more(both.map(|points| self.around(points)[at]));
            if around.is_finite() { around } else { 0. }
        });
        size.is_finite().then_some(Build {
            size: size.round() as i32,
            waist: waist.round() as i32,
            curves: chest.max(hips).round() as i32,
        })
    }

    /// How wide and deep together the chest, the waist and the hips are, without the arms.
    fn around(&self, points: &[Point]) -> [f32; 3] {
        const HEIGHTS: [[f32; 2]; 3] = [[0.76, 0.86], [0.64, 0.72], [0.48, 0.58]];
        // By where a point was before, so that a wide hip does not become an arm.
        let Some(parts) = Parts::of(&self.surface) else {
            return [0.; 3];
        };
        HEIGHTS.map(|[from, to]| {
            let usual = self.surface.points.iter().zip(points);
            let here = usual.filter(|(usual, _)| {
                let up = parts.up(**usual);
                (from..to).contains(&up) && !parts.is_arm(**usual)
            });
            let edges = here.fold(
                [f32::MAX, f32::MIN, f32::MAX, f32::MIN],
                |edges, (_, now)| {
                    let [left, right, back, front] = edges;
                    [
                        left.min(now[0]),
                        right.max(now[0]),
                        back.min(now[1]),
                        front.max(now[1]),
                    ]
                },
            );
            edges[1] - edges[0] + edges[3] - edges[2]
        })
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Not a body, only a straight post from the ground to 100, and an arm of one triangle beside it.
    fn post() -> Body {
        let mut points = Vec::new();
        let mut triangles = Vec::new();
        for z in 0..=10_u16 {
            points.extend(
                [[-10., -4.], [10., -4.], [10., 6.], [-10., 6.]]
                    .map(|[x, y]| [x, y, f32::from(z) * 10.]),
            );
            for side in 0..if z < 10 { 4 } else { 0 } {
                let [a, b] = [side, (side + 1) % 4].map(|corner| z * 4 + corner);
                triangles.extend([[a, b, a + 4], [b, b + 4, a + 4]]);
            }
        }
        let arm = points.len() as u16;
        points.extend([[30., 0., 75.], [30., 0., 85.], [40., 0., 80.]]);
        triangles.push([arm, arm + 1, arm + 2]);
        // At 60 it gets 5 wider on each side, and 2 deeper in front.
        let wide = [
            (24, [-5., 0., 0.]),
            (25, [5., 0., 0.]),
            (26, [5., 2., 0.]),
            (27, [-5., 2., 0.]),
        ];
        Body {
            surface: Surface {
                points,
                on_texture: Vec::new(),
                triangles,
            },
            morphs: HashMap::from([("waist".into(), wide.to_vec())]),
        }
    }
    fn slider(name: &str, share: f32) -> Slider {
        Slider {
            name: name.into(),
            slim: share,
            heavy: share,
        }
    }

    #[test]
    fn a_form_is_as_wide_as_the_sliders_make_it() {
        let body = post();
        // The arm does not count.
        assert_eq!(body.form(&[]), Some(vec![[100, 60, -40]; RINGS]));
        let form = body.form(&[slider("Waist", 1.)]).unwrap();
        // The two next to the wide place, which is between them.
        assert_eq!(form[12..14], [[143, 77, -40]; 2], "{form:?}");
        assert_eq!([form[0], form[RINGS - 1]], [[100, 60, -40]; 2]);
        let less = body.form(&[slider("Waist", -1.)]).unwrap();
        assert_eq!(less[12..14], [[57, 43, -40]; 2], "{less:?}");
        // Those for another body say nothing about this one.
        assert_eq!(body.form(&[slider("Elbow", 1.)]), None);
    }

    #[test]
    fn a_body_with_a_hole_has_no_form() {
        let mut body = post();
        body.surface.triangles.retain(|corners| corners[0] / 4 != 7);
        assert_eq!(body.form(&[]), None);
    }
}
