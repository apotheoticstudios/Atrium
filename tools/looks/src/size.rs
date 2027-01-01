//! How a preset changes the body, as a few numbers. The names of presets rarely say that.
use crate::figure::{Figure, Mesh};
use crate::files::{Files, below};
use crate::form::{Cuts, Form, Parts};
use crate::kinds::Build;
use crate::nif::{self, Moves, Point, Surface};
use crate::rules::Sex;
use crate::shapes::Slider;
use std::collections::{BTreeSet, HashMap};
use std::path::Path;
use std::{fs, io};

/// A mesh for somebody heavy, its points for somebody slim, and what moves both.
struct Moved {
    surface: Surface,
    slim: Vec<Point>,
    morphs: HashMap<String, Moves>,
}

/// The body that is installed.
pub struct Body {
    mesh: Moved,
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
    // A head is the same for everybody.
    let for_slim = mesh.replace("_1.nif", "_0.nif");
    let (mut all, mut slim) = (None, None);
    files.read_all(&BTreeSet::from([mesh, for_slim.clone()]), |name, file| {
        if name == for_slim {
            slim = nif::surface(file);
        }
        if !name.ends_with("_0.nif") {
            let morphs = nif::read(file).and_then(|mesh| mesh.morphs);
            all = nif::surface(file).map(|surface| (surface, morphs));
        }
    })?;
    let Some((surface, morphs)) = all else {
        return Ok(None);
    };
    let mut moves = None;
    if let Some(morphs) = morphs {
        let morphs = BTreeSet::from([below("meshes", &morphs)]);
        files.read_all(&morphs, |_, file| moves = nif::moves(file))?;
    }
    let slim = slim.map(|slim| slim.points);
    let slim = slim.filter(|slim| slim.len() == surface.points.len());
    Ok(Some(Moved {
        slim: slim.unwrap_or_else(|| surface.points.clone()),
        surface,
        morphs: moves.unwrap_or_default(),
    }))
}

impl Moved {
    /// Its points with these sliders for somebody of this weight, from 0 to 1, as the game does it. And whether at
    /// least one of the sliders is for this mesh.
    fn with(&self, sliders: &[Slider], weight: f32) -> (Vec<Point>, bool) {
        let between = |slim: f32, heavy: f32| slim + (heavy - slim) * weight;
        let both = self.slim.iter().zip(&self.surface.points);
        let points = both.map(|(slim, heavy)| [0, 1, 2].map(|i| between(slim[i], heavy[i])));
        let mut points: Vec<Point> = points.collect();
        let share = |slider: &Slider| between(slider.slim, slider.heavy);
        let is_known = self.move_by(&mut points, sliders, share);
        (points, is_known)
    }

    fn move_by(
        &self,
        points: &mut [Point],
        all: &[Slider],
        share: impl Fn(&Slider) -> f32,
    ) -> bool {
        let mut is_known = false;
        for slider in all {
            let Some(moves) = self.morphs.get(&slider.name.to_lowercase()) else {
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
}

impl Body {
    /// `None` without a body that has morphs, or if this cannot read it.
    pub fn read(files: &Files, sex: Sex) -> io::Result<Option<Self>> {
        let body = moved(files, nif::body_of(sex == Sex::Female))?;
        let body = body.filter(|mesh| !mesh.morphs.is_empty());
        Ok(body.map(|mesh| Self {
            mesh,
            is_man: sex == Sex::Male,
        }))
    }

    /// As BodySlide builds it without a preset: from the mesh that it starts from, with the `usual` sliders. What is
    /// installed can have a shape in it, and each other one would come on top. Nothing changes if that file is another
    /// body, or cannot be read.
    pub fn without_shape(&mut self, start: &Path, usual: &[Slider]) {
        let start = fs::read(start).ok().and_then(|file| nif::surface(&file));
        let start = start.filter(|own| own.points.len() == self.mesh.surface.points.len());
        let Some(Surface { points: start, .. }) = start else {
            return;
        };
        let both = [
            |slider: &Slider| slider.slim,
            |slider: &Slider| slider.heavy,
        ];
        let [slim, heavy] = both.map(|share| {
            let mut points = start.clone();
            self.mesh.move_by(&mut points, usual, share);
            points
        });
        self.mesh.slim = slim;
        self.mesh.surface.points = heavy;
    }

    /// Its points with these sliders. `None` if they are for another body.
    fn with(&self, sliders: &[Slider], weight: f32) -> Option<Vec<Point>> {
        let (points, is_known) = self.mesh.with(sliders, weight);
        (is_known || sliders.is_empty()).then_some(points)
    }

    /// Whether a shape is in it already, so that each other one comes on top. That is so if it is none of
    /// `built`: the mesh that BodySlide starts from, moved by these sliders. `None` if that is another body.
    pub fn has_shape(&self, start: &[Point], built: &[Vec<Slider>]) -> Option<bool> {
        // In units of the game. A body is about 120 high.
        const FAR: f32 = 0.5;
        let is_this = |sliders: &Vec<Slider>| {
            let mut points = start.to_vec();
            self.mesh
                .move_by(&mut points, sliders, |slider| slider.heavy);
            let mut both = points.iter().zip(&self.mesh.surface.points);
            both.all(|(a, b)| (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f32>() < FAR * FAR)
        };
        (start.len() == self.mesh.surface.points.len()).then(|| !built.iter().any(is_this))
    }

    /// Somebody of this weight, from 0 to 1, with these sliders. `None` if they are for another body, or if this
    /// cannot cover it.
    pub fn figure(&self, sliders: &[Slider], parts: &Ends, weight: f32) -> Option<Figure> {
        let parts = parts.0.iter().flatten();
        let parts = parts.map(|part| (part.with(sliders, weight).0, &part.surface.triangles));
        let parts: Vec<_> = parts.collect();
        let parts = parts
            .iter()
            .map(|(points, triangles)| Mesh { points, triangles });
        let parts: Vec<_> = parts.collect();
        let now = self.with(sliders, weight)?;
        let body = Mesh {
            points: &self.mesh.surface.points,
            triangles: &self.mesh.surface.triangles,
        };
        Figure::of(body, &now, &parts, !self.is_man)
    }

    /// For a plain dummy with these sliders. `None` if something of the body is missing.
    pub fn form(&self, sliders: &[Slider], weight: f32) -> Option<Form> {
        let cuts = Cuts::of(&self.mesh.surface.points, &self.mesh.surface.triangles);
        cuts?.form(&self.with(sliders, weight)?)
    }

    /// How much more there is of the body with these sliders, in percent of what it is now. This is for words that say
    /// what people get, so it is somebody between slim and heavy. `None` if they are for another body.
    pub fn more(&self, sliders: &[Slider]) -> Option<Build> {
        let both = [&self.with(&[], 0.5)?, &self.with(sliders, 0.5)?];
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
        let Some(parts) = Parts::of(&self.mesh.surface.points) else {
            return [0.; 3];
        };
        HEIGHTS.map(|[from, to]| {
            let usual = self.mesh.surface.points.iter().zip(points);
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
            [0, 1, 2].map(|i| self.mesh.surface.points.iter().map(|p| p[i]).sum::<f32>() / count);
        let parts = self.mesh.surface.triangles.iter().map(|corners| {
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
