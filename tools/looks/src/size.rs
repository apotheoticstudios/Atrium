//! How much larger or smaller a preset makes the body, as one number. The names of presets rarely say
//! that.
use crate::files::{Files, below};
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

impl Body {
    /// `None` without a body that has morphs, or if this cannot read it.
    pub fn read(files: &Files, sex: Sex) -> io::Result<Option<Self>> {
        let word = match sex {
            Sex::Female => "female",
            Sex::Male => "male",
        };
        let mesh = format!("meshes\\actors\\character\\character assets\\{word}body_1.nif");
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

    /// How much more room the body takes with these sliders, in percent of what it takes now. Between
    /// somebody slim and somebody heavy. `None` if they are for another body.
    pub fn more(&self, sliders: &[Slider]) -> Option<i32> {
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
        let [usual, now] = [&self.surface.points, &points].map(|points| self.room(points));
        let more = (now / usual - 1.) * 100.;
        (is_known && more.is_finite()).then_some(more.round() as i32)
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
