//! How a preset changes the body, as a few numbers. The names of presets rarely say that.
use crate::files::{Files, below};
use crate::form::{Cuts, Form, Parts};
use crate::kinds::Build;
use crate::nif::{self, Moves, Point, Surface};
use crate::rules::Sex;
use crate::shapes::Slider;
use std::collections::{BTreeSet, HashMap};
use std::io;

/// The body that is installed, for somebody heavy.
pub struct Body {
    surface: Surface,
    cuts: Option<Cuts>,
    morphs: HashMap<String, Moves>,
}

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
        Ok(moves.map(|morphs| Self {
            cuts: Cuts::of(&surface.points, &surface.triangles),
            surface,
            morphs,
        }))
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

    /// For a plain dummy with these sliders. `None` if something of the body is missing.
    pub fn form(&self, sliders: &[Slider]) -> Option<Form> {
        self.cuts.as_ref()?.form(&self.with(sliders)?)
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
        let Some(parts) = Parts::of(&self.surface.points) else {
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
