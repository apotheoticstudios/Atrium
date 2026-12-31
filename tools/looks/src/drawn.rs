//! Where on the body a tattoo is, and whether there is anything to see, from its texture and the body that
//! is installed. Names do not say it for most of them.
use crate::files::Files;
use crate::nif::{self, Surface};
use crate::paints::{Area, Paints};
use crate::rules::{Sex, in_parallel, is_fine};
use shared::texture::Texture;
use std::collections::{BTreeSet, HashMap};
use std::fs::File;
use std::io;

/// Of the texture on each side. A tattoo has to be on much of a part to count, so this is fine enough.
const SIDE: usize = 64;

/// Which part of the body each place of its texture is on.
struct Map(Vec<Option<&'static str>>);

/// What a drawing says about itself.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Drawn {
    Empty,
    /// Nothing if it is on several parts.
    On(Option<&'static str>),
}

/// By the names of the tattoos. Those in archives are not there, since all of a file would have to be read.
// shortcut: so a pack in an archive only has its names. Enough while they say it, as most of them do.
pub fn of_paints(files: &Files, paints: &Paints) -> io::Result<HashMap<String, Drawn>> {
    let Some(map) = Map::read(files)? else {
        return Ok(HashMap::new());
    };
    let all: Vec<_> = paints.iter().filter(|(name, _)| is_fine(name)).collect();
    let drawn = in_parallel(&all, |(name, parts)| {
        let mut on = Drawn::Empty;
        for (area, path) in *parts {
            let mut file = File::open(files.data.find(path)?).ok()?;
            let texture = Texture::read(&mut file, SIDE)?;
            match (map.look(&texture), area) {
                (Drawn::Empty, _) => (),
                (seen, Area::Body) => on = seen,
                _ => on = Drawn::On(None),
            }
        }
        Some(((*name).clone(), on))
    });
    Ok(drawn.into_iter().flatten().collect())
}

impl Map {
    /// That of women, or else of men. Both have the same parts at nearly the same places.
    fn read(files: &Files) -> io::Result<Option<Self>> {
        for sex in [Sex::Female, Sex::Male] {
            let mesh = BTreeSet::from([nif::body_of(sex == Sex::Female)]);
            let mut map = None;
            files.read_all(&mesh, |_, file| {
                map = nif::surface(file).and_then(|surface| Self::of(&surface));
            })?;
            if map.is_some() {
                return Ok(map);
            }
        }
        Ok(None)
    }

    fn of(surface: &Surface) -> Option<Self> {
        let parts = Parts::of(surface)?;
        let mut counts: Vec<HashMap<&'static str, usize>> = vec![HashMap::new(); SIDE * SIDE];
        for corners in &surface.triangles {
            let at = corners.map(usize::from);
            let places = at.map(|at| surface.on_texture.get(at).copied());
            let [Some(a), Some(b), Some(c)] = places else {
                return None;
            };
            let points = at.map(|at| surface.points[at]);
            let middle = [0, 1, 2].map(|i| points.iter().map(|point| point[i]).sum::<f32>() / 3.);
            let part = parts.at(middle);
            // Some places in it, close enough to each other for a triangle of the lowest detail.
            for (one, two) in (0..=8).flat_map(|one| (0..=8 - one).map(move |two| (one, two))) {
                let [one, two] = [one, two].map(|share| share as f32 / 8.);
                let of = |i: usize| a[i] * one + b[i] * two + c[i] * (1. - one - two);
                let [x, y] = [of(0), of(1)].map(|at| (at.rem_euclid(1.) * SIDE as f32) as usize);
                *counts[y.min(SIDE - 1) * SIDE + x.min(SIDE - 1)]
                    .entry(part)
                    .or_default() += 1;
            }
        }
        let most = |count: HashMap<&'static str, usize>| {
            let mut all: Vec<_> = count.into_iter().map(|(part, n)| (n, part)).collect();
            all.sort_unstable();
            all.last().map(|(_, part)| *part)
        };
        Some(Self(counts.into_iter().map(most).collect()))
    }

    fn look(&self, texture: &Texture) -> Drawn {
        let place = |at: usize| (at as f32 + 0.5) / SIDE as f32;
        let (mut all, mut of_part) = (0, HashMap::<_, u32>::new());
        for (at, part) in self.0.iter().enumerate() {
            let solid = texture.at([place(at % SIDE), place(at / SIDE)])[3];
            // Some have a veil on all of it that nobody sees.
            let solid = u32::from(solid.saturating_sub(8));
            all += solid;
            if let Some(part) = part {
                *of_part.entry(*part).or_default() += solid;
            }
        }
        if all == 0 {
            return Drawn::Empty;
        }
        let on_body: u32 = of_part.values().sum();
        let most = of_part.into_iter().max_by_key(|(part, sum)| (*sum, *part));
        // Two thirds, since a drawing seldom ends where a part does.
        let most = most.filter(|(_, sum)| *sum > 0 && sum * 3 >= on_body * 2);
        Drawn::On(most.map(|(part, _)| part))
    }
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
    pub fn of(surface: &Surface) -> Option<Self> {
        let heights = || surface.points.iter().map(|point| point[2]);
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
        for point in &surface.points {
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

    pub fn height(&self) -> f32 {
        self.height
    }

    /// From 0 at the feet to 1 at the neck.
    pub fn up(&self, point: [f32; 3]) -> f32 {
        (point[2] - self.low) / self.height
    }

    fn step(&self, point: [f32; 3]) -> usize {
        ((self.up(point) * STEPS as f32) as usize).min(STEPS - 1)
    }

    pub fn is_arm(&self, point: [f32; 3]) -> bool {
        let (up, side) = (self.up(point), point[0].abs() / self.height);
        up > 0.55 && side > if up > 0.7 { 0.12 } else { 0.165 }
    }

    fn at(&self, point: [f32; 3]) -> &'static str {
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

    /// Not a body, only a flat piece for each part at its height, with its own field of the texture.
    fn body() -> Surface {
        let pieces = [
            ("legs", [5., 0., 20.]),
            ("legs", [5., -4., 50.]),
            ("belly", [0., 5., 65.]),
            ("back", [0., -5., 65.]),
            ("chest", [0., 5., 82.]),
            ("back", [0., -5., 82.]),
            ("arms", [20., 0., 80.]),
            ("neck", [0., 0., 98.]),
        ];
        // Its front and its back at each height.
        let edges = (0..=50).flat_map(|z| [-5., 5.].map(|y| [0., y, z as f32 * 2.]));
        let points: Vec<_> = edges.collect();
        let mut surface = Surface {
            on_texture: vec![[0.; 2]; points.len()],
            points,
            triangles: Vec::new(),
        };
        for (at, (_, [x, y, z])) in pieces.into_iter().enumerate() {
            for (right, up) in [(0., 0.), (1., 0.), (0., 1.)] {
                surface.points.push([x + right, y, z + up]);
                surface.on_texture.push([(at as f32 + right) / 8., up]);
            }
            let first = (surface.points.len() - 3) as u16;
            surface.triangles.push([first, first + 1, first + 2]);
        }
        surface
    }

    /// With one colour for each place, and something to see only in these fields.
    fn texture(fields: &[usize]) -> Texture {
        let number = |number: u32| number.to_le_bytes();
        let mut file = b"DDS ".to_vec();
        let mut head = [0u32; 31];
        (head[2], head[3]) = (SIDE as u32, SIDE as u32);
        head[21] = 32;
        (head[22], head[23], head[24], head[25]) = (0xFF, 0xFF00, 0xFF_0000, 0xFF00_0000);
        file.extend(head.into_iter().flat_map(number));
        for at in 0..SIDE * SIDE {
            let is_seen = fields.contains(&(at % SIDE / 8));
            file.extend([9, 9, 9, if is_seen { 255 } else { 3 }]);
        }
        Texture::read(&mut std::io::Cursor::new(file), SIDE).unwrap()
    }

    #[test]
    fn a_drawing_is_where_it_is_on_the_body() {
        let map = Map::of(&body()).unwrap();
        for (fields, on) in [
            (&[][..], Drawn::Empty),
            (&[0], Drawn::On(Some("legs"))),
            (&[1], Drawn::On(Some("legs"))),
            (&[2], Drawn::On(Some("belly"))),
            (&[3], Drawn::On(Some("back"))),
            (&[4], Drawn::On(Some("chest"))),
            (&[3, 5], Drawn::On(Some("back"))),
            (&[6], Drawn::On(Some("arms"))),
            (&[7], Drawn::On(Some("neck"))),
            (&[2, 4, 6], Drawn::On(None)),
        ] {
            assert_eq!(map.look(&texture(fields)), on, "{fields:?}");
        }
        let flat = Surface {
            points: vec![[0.; 3]],
            ..body()
        };
        assert!(Map::of(&flat).is_none());
    }
}
