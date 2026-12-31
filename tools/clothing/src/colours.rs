//! Which pieces go together by their colours.
use crate::draw::colour;
use crate::mesh::{Point, Shape};
use crate::texture::Texture;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;
use std::{fs, process};

/// What is not there any more stays in the file, until there is so much that all begins anew.
const MOST: usize = 20_000;

/// What was found before, by the names that the pictures have.
#[derive(Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Known {
    /// Of pieces, as `strong` says it.
    pub strong: HashMap<String, Seen>,
    /// Of clothes, how much of a body they leave bare.
    pub bare: HashMap<String, Seen>,
}

#[derive(Clone, Deserialize, Serialize)]
pub struct Seen {
    pub found: Option<f32>,
    /// The textures that it is from, with what changes if somebody replaces them.
    pub from: Vec<String>,
}

/// Without a file, or with a damaged one, nothing is known.
pub fn known(file: Option<&Path>) -> Known {
    let text = file.and_then(|file| fs::read(file).ok());
    let known: Option<Known> = text.and_then(|text| serde_json::from_slice(&text).ok());
    let known = known.filter(|known| known.strong.len() + known.bare.len() < MOST);
    known.unwrap_or_default()
}

/// If this does not work, the next plan only takes longer.
pub fn keep(known: &Known, file: &Path) -> Option<()> {
    fs::create_dir_all(file.parent()?).ok()?;
    // Nobody finds half a file under this name.
    let part = file.with_extension(process::id().to_string());
    fs::write(&part, serde_json::to_vec(known).ok()?).ok()?;
    fs::rename(part, file).ok()
}

/// The strong colour of a piece, as a place on the circle of all colours: 0 is red, 120 green and
/// 240 blue. `None` for what goes with everything: grey, black and white, brown and leather, and
/// what has many colours.
pub fn strong(shapes: &[Shape], textures: &[Option<&Texture>]) -> Option<f32> {
    let (mut sum, mut all, mut colourful) = ([0.; 3], 0., 0.);
    for (shape, texture) in shapes.iter().zip(textures) {
        for triangle in &shape.triangles {
            let size = size(triangle.map(|at| shape.points[usize::from(at)]));
            if let Some(part) = colour(shape, *texture, *triangle, [1. / 3.; 3]) {
                sum = [0, 1, 2].map(|i| sum[i] + part[i] * size);
                all += size;
                colourful += width(part) * size;
            }
        }
    }
    // Different colours make a dull one together.
    let is_one = width(sum) > colourful * 0.7;
    hue(sum.map(|part| part / all)).filter(|_| is_one)
}

/// How far this is from grey.
fn width([red, green, blue]: [f32; 3]) -> f32 {
    red.max(green).max(blue) - red.min(green).min(blue)
}

fn hue([red, green, blue]: [f32; 3]) -> Option<f32> {
    let (most, wide) = (red.max(green).max(blue), width([red, green, blue]));
    let strength = wide / most;
    let hue = if most == red {
        (green - blue) / wide
    } else if most == green {
        2. + (blue - red) / wide
    } else {
        4. + (red - green) / wide
    };
    let hue = (hue * 60.).rem_euclid(360.);
    let is_brown = (10. ..50.).contains(&hue);
    // Real leather and wool have up to 0.4, a red robe 0.7 and a pink dress 0.25.
    (strength > if is_brown { 0.7 } else { 0.24 }).then_some(hue)
}

/// Red and green, for example, but not red and orange.
pub fn clash(a: Option<&f32>, b: Option<&f32>) -> bool {
    let (Some(a), Some(b)) = (a, b) else {
        return false;
    };
    let apart = (a - b).abs();
    apart.min(360. - apart) > 50.
}

/// Of a triangle.
fn size([a, b, c]: [Point; 3]) -> f32 {
    let side = |to: Point| [to[0] - a[0], to[1] - a[1], to[2] - a[2]];
    let (b, c) = (side(b), side(c));
    let across = [
        b[1] * c[2] - b[2] * c[1],
        b[2] * c[0] - b[0] * c[2],
        b[0] * c[1] - b[1] * c[0],
    ];
    across.iter().map(|part| part * part).sum::<f32>().sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::made_nif::dds;
    use std::io::Cursor;

    #[test]
    fn knows_strong_colours() {
        let of = |red, green, blue| hue([red, green, blue]);
        assert_eq!(of(0.7, 0.2, 0.2), Some(0.));
        assert_eq!(of(0.2, 0.7, 0.2), Some(120.));
        assert_eq!(of(0.2, 0.2, 0.7), Some(240.));
        assert_eq!(of(0.7, 0.2, 0.7), Some(300.));
        // Grey, black, leather, sand, and a mesh without anything to see.
        for [red, green, blue] in [
            [0.5, 0.5, 0.5],
            [0., 0., 0.],
            [0.38, 0.29, 0.23],
            [0.8, 0.7, 0.45],
            [0.5, 0.45, 0.45],
            [f32::NAN; 3],
        ] {
            assert_eq!(of(red, green, blue), None, "{red} {green} {blue}");
        }
        let clash = |a: f32, b: f32| clash(Some(&a), Some(&b)) && clash(Some(&b), Some(&a));
        assert!(clash(0., 120.) && clash(240., 0.) && clash(120., 200.));
        assert!(!clash(0., 40.) && !clash(350., 20.));
        assert!(!super::clash(None, Some(&1.)) && !super::clash(None, None));
    }

    /// A red coat with a small green belt is red. One where both are as large goes with all.
    #[test]
    fn a_large_part_counts_more() {
        let read = |pixel: &[u8]| {
            let file = dds(b"BGRA", [1, 1], 1, pixel);
            Texture::read(&mut Cursor::new(file), 64).unwrap()
        };
        let (red, green) = (read(&[20, 30, 150, 255]), read(&[20, 150, 30, 255]));
        let part = |size: f32, hole| Shape {
            points: vec![[0., 0., 0.], [size, 0., 0.], [0., 0., size]],
            triangles: vec![[0, 1, 2]],
            on_texture: vec![[0.; 2]; 3],
            hole,
            ..Shape::default()
        };
        let of = |a, b| strong(&[a, b], &[Some(&red), Some(&green)]);
        let hue = of(part(10., None), part(2., None)).unwrap();
        assert!(!(20. ..340.).contains(&hue), "{hue}");
        assert_eq!(of(part(10., None), part(10., None)), None);
        // What nobody sees does not count.
        let hue = of(part(10., None), part(10., Some(255))).unwrap();
        assert!(!(20. ..340.).contains(&hue), "{hue}");
        assert_eq!(strong(&[], &[]), None);
    }
}
