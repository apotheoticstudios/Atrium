//! How a preset changes the body, as a few numbers. The names of presets rarely say that.
use crate::figure::{Figure, Mesh};
use crate::files::{Files, below};
use crate::form::{Cuts, Form, Parts};
use crate::kinds::Build;
use crate::nif::{self, Moves, Point, Surface};
use crate::rules::Sex;
use crate::shapes::Slider;
use std::collections::{BTreeSet, HashMap};
use std::io;

/// A mesh, and what moves it.
type Moved = (Surface, HashMap<String, Moves>);

/// The body that is installed, for somebody heavy.
pub struct Body {
    surface: Surface,
    morphs: HashMap<String, Moves>,
    is_man: bool,
}

/// Its hands, feet and head, as far as they can be read.
pub struct Ends([Option<Moved>; 3]);

impl Ends {
    pub fn read(files: &Files, sex: Sex) -> io::Result<Self> {
        let [hands, feet, head] = nif::parts_of(sex == Sex::Female);
        Ok(Self([
            moved(files, hands)?,
            moved(files, feet)?,
            moved(files, head)?,
        ]))
    }
}

/// `None` if this cannot read the mesh. Many have nothing that moves them.
fn moved(files: &Files, mesh: String) -> io::Result<Option<Moved>> {
    let mut all = None;
    files.read_all(&BTreeSet::from([mesh]), |_, file| {
        let morphs = nif::read(file).and_then(|mesh| mesh.morphs);
        all = nif::surface(file).map(|surface| (surface, morphs));
    })?;
    let Some((surface, morphs)) = all else {
        return Ok(None);
    };
    let mut moves = None;
    if let Some(morphs) = morphs {
        let morphs = BTreeSet::from([below("meshes", &morphs)]);
        files.read_all(&morphs, |_, file| moves = nif::moves(file))?;
    }
    Ok(Some((surface, moves.unwrap_or_default())))
}

/// Between somebody slim and somebody heavy.
fn between(slider: &Slider) -> f32 {
    f32::midpoint(slider.slim, slider.heavy)
}

/// Whether at least one of the sliders is for this mesh.
fn move_by(
    morphs: &HashMap<String, Moves>,
    points: &mut [Point],
    all: &[Slider],
    share: fn(&Slider) -> f32,
) -> bool {
    let mut is_known = false;
    for slider in all {
        let Some(moves) = morphs.get(&slider.name.to_lowercase()) else {
            continue;
        };
        is_known = true;
        let share = share(slider);
        for (at, far) in moves {
            if let Some(point) = points.get_mut(usize::from(*at)) {
                (0..3).for_each(|i| point[i] += far[i] * share);
            }
        }
    }
    is_known
}

impl Body {
    /// `None` without a body that has morphs, or if this cannot read it.
    pub fn read(files: &Files, sex: Sex) -> io::Result<Option<Self>> {
        let body = moved(files, nif::body_of(sex == Sex::Female))?;
        let body = body.filter(|(_, morphs)| !morphs.is_empty());
        Ok(body.map(|(surface, morphs)| Self {
            surface,
            morphs,
            is_man: sex == Sex::Male,
        }))
    }

    /// Its points with these sliders, between somebody slim and somebody heavy. `None` if they are for
    /// another body.
    fn with(&self, sliders: &[Slider]) -> Option<Vec<Point>> {
        let mut points = self.surface.points.clone();
        let is_known = move_by(&self.morphs, &mut points, sliders, between);
        (is_known || sliders.is_empty()).then_some(points)
    }

    /// Whether a shape is in it already, so that each other one comes on top. That is so if it is none of
    /// `built`: the mesh that BodySlide starts from, moved by these sliders. `None` if that is another body.
    pub fn has_shape(&self, start: &[Point], built: &[Vec<Slider>]) -> Option<bool> {
        // In units of the game. A body is about 120 high.
        const FAR: f32 = 0.5;
        let is_this = |sliders: &Vec<Slider>| {
            let mut points = start.to_vec();
            move_by(&self.morphs, &mut points, sliders, |slider| slider.heavy);
            let mut both = points.iter().zip(&self.surface.points);
            both.all(|(a, b)| (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f32>() < FAR * FAR)
        };
        (start.len() == self.surface.points.len()).then(|| !built.iter().any(is_this))
    }

    /// Somebody with these sliders. `None` if they are for another body, or if this cannot cover it.
    pub fn figure(&self, sliders: &[Slider], parts: &Ends) -> Option<Figure> {
        let parts = parts.0.iter().flatten().map(|(surface, morphs)| {
            let mut points = surface.points.clone();
            move_by(morphs, &mut points, sliders, between);
            (points, surface)
        });
        let parts: Vec<_> = parts.collect();
        let parts = parts.iter().map(|(points, surface)| Mesh {
            points,
            triangles: &surface.triangles,
        });
        let parts: Vec<_> = parts.collect();
        let now = self.with(sliders)?;
        let body = Mesh {
            points: &self.surface.points,
            triangles: &self.surface.triangles,
        };
        Figure::of(body, &now, &parts, !self.is_man)
    }

    /// For a plain dummy with these sliders. `None` if something of the body is missing.
    pub fn form(&self, sliders: &[Slider]) -> Option<Form> {
        let cuts = Cuts::of(&self.surface.points, &self.surface.triangles);
        cuts?.form(&self.with(sliders)?)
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
            curves: if self.is_man { chest } else { chest.max(hips) }.round() as i32,
            is_man: self.is_man,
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

#[cfg(test)]
mod tests {
    #[test]
    fn only_adults_have_a_body_here() {
        for female in [false, true] {
            let all = crate::nif::parts_of(female)
                .into_iter()
                .chain([crate::nif::body_of(female)]);
            for file in all {
                let name = file.rsplit('\\').next().unwrap();
                assert!(name.starts_with(if female { "female" } else { "male" }));
                assert!(!atrium_plugins::childish(&file), "{file}");
            }
        }
    }
}
