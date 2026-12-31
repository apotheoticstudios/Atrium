//! The shapes and textures of clothes, for a window that shows them in 3D. The same clothes as in
//! the pictures, so also never a body.
use crate::draw::encode;
use crate::mesh::{self, Shape};
use crate::picture::{Meshes, NOTHING, UNREADABLE, why};
use crate::rules::in_parallel;
use atrium_plugins::{Data, Game};
use serde::Serialize;
use std::io;

/// Of a texture, on the longer side.
const SIZE: usize = 512;
/// The points of all shapes together.
const MOST: usize = 400_000;

#[derive(Serialize)]
pub struct Model {
    shapes: Vec<Part>,
    /// Each is a PNG as the address of an image.
    textures: Vec<String>,
}

/// The numbers are packed as base64, with the lowest byte first.
#[derive(Serialize)]
struct Part {
    /// Three numbers of four bytes for each point.
    points: String,
    /// The same, or empty.
    normals: String,
    /// The place on the texture: two numbers of four bytes for each point, or empty.
    places: String,
    /// Three numbers of two bytes each.
    triangles: String,
    texture: Option<usize>,
    /// Nobody sees what is not more solid than this.
    hole: Option<u8>,
}

/// Or why there is none.
pub fn model(
    game: &Game,
    data: &Data,
    female: bool,
    thing: &str,
) -> io::Result<Result<Model, &'static str>> {
    let meshes = Meshes::read(game, data)?;
    Ok(meshes.both(thing).and_then(|both| {
        let why = why(&both);
        let [men, women] = both;
        let (_, worn) = if female { women } else { men }.map_err(|own| why.unwrap_or(own))?;
        made(&meshes, Meshes::shapes(&worn, mesh::clothes)?)
    }))
}

fn made(meshes: &Meshes, shapes: Vec<Shape>) -> Result<Model, &'static str> {
    let shapes = fit_to_show(shapes)?;
    let read = meshes.textures(&shapes, SIZE);
    let textures: Vec<_> = read
        .iter()
        .filter_map(|(name, texture)| Some((*name, texture.as_ref()?)))
        .collect();
    let part = |shape: &Shape| {
        let texture = textures.iter().position(|(name, _)| *name == shape.texture);
        let corners = shape.triangles.as_flattened().iter();
        let corners: Vec<_> = corners.flat_map(|at| at.to_le_bytes()).collect();
        Part {
            points: numbers(shape.points.as_flattened()),
            normals: numbers(shape.normals.as_flattened()),
            places: numbers(shape.on_texture.as_flattened()),
            triangles: base64(&corners),
            texture,
            // Only a texture has holes.
            hole: shape.hole.filter(|_| texture.is_some()),
        }
    };
    let shapes = shapes.iter().map(part).collect();
    let textures = in_parallel(&textures, |(_, texture)| {
        let (wide, colours) = texture.at_most(SIZE);
        let png = encode(&colours, wide, None).map_err(|_| UNREADABLE)?;
        Ok(format!("data:image/png;base64,{}", base64(&png)))
    });
    let textures = textures.into_iter().collect::<Result<_, _>>()?;
    Ok(Model { shapes, textures })
}

/// Those that a window can show, or why there are none.
fn fit_to_show(mut shapes: Vec<Shape>) -> Result<Vec<Shape>, &'static str> {
    if shapes.is_empty() {
        return Err(NOTHING);
    }
    shapes.retain(is_whole);
    if shapes.is_empty() {
        return Err(UNREADABLE);
    }
    let points: usize = shapes.iter().map(|shape| shape.points.len()).sum();
    let triangles: usize = shapes.iter().map(|shape| shape.triangles.len()).sum();
    // A whole surface has about two triangles for each point.
    if points.max(triangles / 2) > MOST {
        return Err("has too many details for 3D");
    }
    for shape in &mut shapes {
        // Without a place on it for each point, a picture has no texture either.
        if shape.on_texture.len() != shape.points.len() {
            shape.on_texture.clear();
            shape.texture.clear();
        }
        if shape.normals.len() != shape.points.len() {
            shape.normals.clear();
        }
    }
    Ok(shapes)
}

/// If all its numbers are some. A damaged mesh can have others.
fn is_whole(shape: &Shape) -> bool {
    let places = shape.on_texture.as_flattened().iter();
    let numbers = shape.points.as_flattened().iter();
    let numbers = numbers.chain(shape.normals.as_flattened()).chain(places);
    numbers.copied().all(f32::is_finite)
}

fn numbers(all: &[f32]) -> String {
    let bytes: Vec<_> = all.iter().flat_map(|n| n.to_le_bytes()).collect();
    base64(&bytes)
}

fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut text = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for three in bytes.chunks(3) {
        let byte = |i: usize| usize::from(three.get(i).copied().unwrap_or(0));
        let bits = byte(0) << 16 | byte(1) << 8 | byte(2);
        for i in 0..4 {
            let letter = char::from(LETTERS[bits >> (18 - 6 * i) & 63]);
            text.push(if i > three.len() { '=' } else { letter });
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plate() -> Shape {
        Shape {
            points: vec![[0., 0., 0.], [1., 0., 0.], [0., 0., 1.]],
            normals: vec![[0., 1., 0.]; 3],
            on_texture: vec![[0.5; 2]; 3],
            triangles: vec![[0, 1, 2]],
            texture: "textures\\a.dds".into(),
            ..Shape::default()
        }
    }

    /// The first ones are the examples of the standard, RFC 4648.
    #[test]
    fn writes_base64() {
        for (bytes, text) in [
            (&b""[..], ""),
            (b"f", "Zg=="),
            (b"fo", "Zm8="),
            (b"foo", "Zm9v"),
            (b"foob", "Zm9vYg=="),
            (b"fooba", "Zm9vYmE="),
            (b"foobar", "Zm9vYmFy"),
            (&[0xFB, 0xFF, 0xBF, 0], "+/+/AA=="),
        ] {
            assert_eq!(base64(bytes), text);
        }
        assert_eq!(numbers(&[1., -2.]), "AACAPwAAAMA=");
    }

    #[test]
    fn numbers_that_are_none_are_left_out() {
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let mut shapes = [plate(), plate(), plate()];
            shapes[0].points[2][1] = bad;
            shapes[1].normals[2][1] = bad;
            shapes[2].on_texture[2][1] = bad;
            for shape in shapes {
                let left = fit_to_show(vec![plate(), shape]).unwrap();
                assert_eq!(left.len(), 1);
                assert!(is_whole(&left[0]));
            }
            let mut shape = plate();
            shape.normals[0][0] = bad;
            assert_eq!(fit_to_show(vec![shape]).unwrap_err(), UNREADABLE);
        }
        assert_eq!(fit_to_show(Vec::new()).unwrap_err(), NOTHING);
    }

    #[test]
    fn what_is_not_there_for_each_point_is_empty() {
        let mut shape = plate();
        shape.normals.pop();
        shape.on_texture.pop();
        let left = fit_to_show(vec![shape]).unwrap();
        assert!(left[0].normals.is_empty() && left[0].on_texture.is_empty());
        assert_eq!(left[0].texture, "");
    }

    #[test]
    fn too_much_is_not_shown() {
        let points = |count| Shape {
            points: vec![[0.; 3]; count],
            ..plate()
        };
        let shown = |shapes| fit_to_show(shapes).map(|shapes| shapes.len());
        let why = Err("has too many details for 3D");
        assert_eq!(shown(vec![points(200_000), points(200_000)]), Ok(2));
        assert_eq!(shown(vec![points(200_000), points(200_001)]), why);
        let triangles = |count| Shape {
            triangles: vec![[0, 1, 2]; count],
            ..plate()
        };
        assert_eq!(shown(vec![triangles(800_000)]), Ok(1));
        assert_eq!(shown(vec![triangles(800_002)]), why);
    }
}
