//! Draws clothes in their colours, and in plain grey where there is no texture.
use crate::mesh::{Point, Shape, dot};
use crate::texture::{Colour, Texture};
use flate2::write::ZlibEncoder;
use flate2::{Compression, Crc};
use std::io::{self, Write};
use std::ops::RangeInclusive;

/// Of the picture, on both sides.
const SIZE: usize = 256;
/// It is drawn this much larger, so that the edges get soft.
const FINER: usize = 3;
const WIDE: usize = SIZE * FINER;
/// Nothing is drawn this close to the edge of the picture.
const FREE: f32 = 8.;
/// How far the clothes are turned, so that they do not look flat.
const TURN: f32 = 0.42;
/// From the left, from above and from the front.
const LIGHT: Point = [-0.40, 0.56, 0.72];

/// How many times the whole picture can be drawn over. Real clothes have a few layers, and with more
/// than this a damaged mesh would take minutes.
const MOST_LAYERS: usize = 300;

/// Of what has no texture.
const CLAY: [f32; 3] = [0.75; 3];
/// The game has strong lights, so its textures are dark. The smaller this is, the lighter the
/// colours get here, and the dark ones most of all.
const LIFT: f32 = 0.5;

/// Enough to know how much of a body is covered.
const COARSE: usize = 128;

/// The bytes of a PNG with a clear background and a note in it. Each shape can have its texture.
/// `None` if there is nothing to see, or far too much.
pub fn draw(shapes: &[Shape], textures: &[Option<&Texture>], note: &str) -> Option<Vec<u8>> {
    let mut paper = Paper::with(shapes, textures, WIDE)?;
    paper.shade();
    paper.png(note)
}

/// How much of what somebody sees is skin and not clothes, from 0 to 1. This makes no picture.
pub fn bare(shapes: &[Shape], textures: &[Option<&Texture>]) -> Option<f32> {
    let paper = Paper::with(shapes, textures, COARSE)?;
    let seen = paper.near.iter().filter(|near| **near > f32::MIN).count();
    let skin = paper.skin.iter().filter(|skin| **skin).count();
    (seen > 0).then_some(skin as f32 / seen as f32)
}

impl Paper {
    fn with(shapes: &[Shape], textures: &[Option<&Texture>], wide: usize) -> Option<Self> {
        let (sin, cos) = TURN.sin_cos();
        // To the right, up, and towards the one who looks.
        let seen = |[x, y, z]: Point| [y * sin - x * cos, z, x * sin + y * cos];
        let used = shapes.iter().flat_map(|shape| {
            let corners = shape.triangles.iter().flatten();
            corners.map(|at| seen(shape.points[usize::from(*at)]))
        });
        let (mut low, mut high) = ([f32::MAX; 2], [f32::MIN; 2]);
        for point in used {
            for side in 0..2 {
                low[side] = low[side].min(point[side]);
                high[side] = high[side].max(point[side]);
            }
        }
        let size = (high[0] - low[0]).max(high[1] - low[1]);
        if size.is_nan() || size <= 0. {
            return None;
        }
        let scale = (1. - 2. * FREE / SIZE as f32) * wide as f32 / size;
        let middle = [0, 1].map(|side| f32::midpoint(low[side], high[side]));
        let on_paper = |point: Point| {
            let [x, y, near] = seen(point);
            let half = wide as f32 / 2.;
            [
                half + (x - middle[0]) * scale,
                half - (y - middle[1]) * scale,
                near * scale,
            ]
        };
        let points =
            |shape: &Shape| -> Vec<_> { shape.points.iter().map(|p| on_paper(*p)).collect() };
        let points: Vec<_> = shapes.iter().map(points).collect();
        let work = shapes.iter().zip(&points).flat_map(|(shape, points)| {
            let triangles = shape.triangles.iter();
            triangles.map(|all| {
                let corners = all.map(|at| points[usize::from(at)]);
                places(corners, 0, wide).count() * places(corners, 1, wide).count()
            })
        });
        if work.sum::<usize>() > MOST_LAYERS * WIDE * WIDE {
            return None;
        }
        let mut paper = Self {
            wide,
            near: vec![f32::MIN; wide * wide],
            light: vec![0.; wide * wide],
            colour: vec![[1.; 3]; wide * wide],
            skin: vec![false; wide * wide],
        };
        for ((shape, points), texture) in shapes.iter().zip(&points).zip(textures) {
            let normals: Vec<_> = shape.normals.iter().map(|normal| seen(*normal)).collect();
            for triangle in &shape.triangles {
                let corners = triangle.map(|at| points[usize::from(at)]);
                let flat = || [flat(corners); 3];
                let own = triangle.map(|at| normals.get(usize::from(at)).copied());
                let normals = match own {
                    [Some(a), Some(b), Some(c)] => [a, b, c],
                    _ => flat(),
                };
                paper.triangle(corners, normals, shape.skin, |parts| {
                    colour(shape, *texture, *triangle, parts)
                });
            }
        }
        Some(paper)
    }
}

/// Of a place in a triangle, by how near it is to each corner. `None` if there is a hole.
pub fn colour(
    shape: &Shape,
    texture: Option<&Texture>,
    triangle: [u16; 3],
    parts: Point,
) -> Option<[f32; 3]> {
    let on_texture = triangle.map(|at| shape.on_texture.get(usize::from(at)).copied());
    let ([Some(a), Some(b), Some(c)], Some(texture)) = (on_texture, texture) else {
        return Some(CLAY);
    };
    let place = [0, 1].map(|i| dot([a[i], b[i], c[i]], parts));
    let [red, green, blue, solid] = texture.at(place);
    if shape.hole.is_some_and(|hole| solid <= hole) {
        return None;
    }
    // All three by the same, or red would become pink.
    let most = f32::from(red.max(green).max(blue).max(1)) / 255.;
    let lift = most.powf(LIFT - 1.) / 255.;
    Some([red, green, blue].map(|part| f32::from(part) * lift))
}

/// The columns (0) or rows (1) with a part of this triangle. All that is drawn is on the paper,
/// because the size was made to fit.
fn places(corners: [Point; 3], side: usize, wide: usize) -> RangeInclusive<usize> {
    let all = corners.map(|corner| corner[side]);
    let low = all.into_iter().fold(f32::MAX, f32::min);
    let high = all.into_iter().fold(f32::MIN, f32::max);
    (low.max(0.) as usize)..=(high.max(0.) as usize).min(wide - 1)
}

/// The direction of a triangle, for a mesh that does not say it.
fn flat([a, b, c]: [Point; 3]) -> Point {
    let side = |to: Point| [to[0] - a[0], a[1] - to[1], to[2] - a[2]];
    let (b, c) = (side(b), side(c));
    [
        b[1] * c[2] - b[2] * c[1],
        b[2] * c[0] - b[0] * c[2],
        b[0] * c[1] - b[1] * c[0],
    ]
}

/// How light a surface with this direction is, from 0 to 1.
fn light(normal: Point) -> f32 {
    let length = dot(normal, normal).sqrt();
    if length.is_nan() || length < 1e-6 {
        return 0.5;
    }
    // The inside of a skirt has its direction away from us.
    let side = if normal[2] < 0. { -length } else { length };
    let straight = dot(normal, LIGHT) / side;
    let soft = (straight * 0.5 + 0.5).max(0.);
    0.16 + 0.80 * soft * soft
}

struct Paper {
    /// Its size, on both sides.
    wide: usize,
    /// How near the nearest thing is at each place.
    near: Vec<f32>,
    light: Vec<f32>,
    /// Without the light.
    colour: Vec<[f32; 3]>,
    /// If that is a part of the body.
    skin: Vec<bool>,
}

impl Paper {
    /// `colour` gets how near a place is to each corner. Without one there is a hole.
    fn triangle(
        &mut self,
        corners: [Point; 3],
        normals: [Point; 3],
        skin: bool,
        colour: impl Fn(Point) -> Option<[f32; 3]>,
    ) {
        let [a, b, c] = corners;
        let area = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
        if area.is_nan() || area.abs() < 1e-6 {
            return;
        }
        for row in places(corners, 1, self.wide) {
            for column in places(corners, 0, self.wide) {
                let (x, y) = (column as f32 + 0.5, row as f32 + 0.5);
                let part = |from: Point, to: Point| {
                    ((to[0] - from[0]) * (y - from[1]) - (to[1] - from[1]) * (x - from[0])) / area
                };
                let parts = [part(b, c), part(c, a), part(a, b)];
                if parts.iter().any(|part| *part < 0.) {
                    continue;
                }
                let mix = |of: [f32; 3]| dot(of, parts);
                let near = mix(corners.map(|corner| corner[2]));
                let at = row * self.wide + column;
                if near > self.near[at]
                    && let Some(colour) = colour(parts)
                {
                    self.near[at] = near;
                    self.colour[at] = colour;
                    self.skin[at] = skin;
                    self.light[at] = light([0, 1, 2].map(|i| mix(normals.map(|n| n[i]))));
                }
            }
        }
    }

    /// Makes it darker where something close by is in front, as in the folds and below a belt.
    fn shade(&mut self) {
        const STEPS: [(isize, isize); 8] = [
            (0, -1),
            (1, -1),
            (1, 0),
            (1, 1),
            (0, 1),
            (-1, 1),
            (-1, 0),
            (-1, -1),
        ];
        let wide = self.wide as isize;
        for row in 0..wide {
            for column in 0..wide {
                let at = (row * wide + column) as usize;
                if self.near[at] == f32::MIN {
                    continue;
                }
                let mut dark = 0.;
                for far in [3, 7, 14] {
                    for (x, y) in STEPS {
                        let (x, y) = (column + x * far, row + y * far);
                        if !(0..wide).contains(&x) || !(0..wide).contains(&y) {
                            continue;
                        }
                        let above = self.near[(y * wide + x) as usize] - self.near[at];
                        // What is much nearer, such as an arm, has no part in it.
                        let far = far as f32;
                        dark += ((above / far - 0.5).clamp(0., 1.)) * (1. - above / 60.).max(0.);
                    }
                }
                self.light[at] *= 1. - (dark / 24.).min(1.) * 0.75;
            }
        }
    }

    fn png(&self, note: &str) -> Option<Vec<u8>> {
        let mut pixels = Vec::with_capacity(SIZE * SIZE);
        let mut is_empty = true;
        for row in 0..SIZE {
            for column in 0..SIZE {
                let fine = |i: usize| (row * FINER + i / FINER) * WIDE + column * FINER + i % FINER;
                let fine = (0..FINER * FINER).map(fine);
                let drawn: Vec<_> = fine.filter(|at| self.near[*at] > f32::MIN).collect();
                let count = drawn.len() as f32;
                let sum = |i: usize| -> f32 {
                    let lit = drawn.iter().map(|at| self.colour[*at][i] * self.light[*at]);
                    lit.sum::<f32>() / count.max(1.)
                };
                is_empty &= drawn.is_empty();
                let solid = count / (FINER * FINER) as f32;
                let pixel = [sum(0), sum(1), sum(2), solid];
                pixels.push(pixel.map(|part| (part * 255.).round() as u8));
            }
        }
        if is_empty {
            return None;
        }
        encode(&pixels, SIZE, Some(note)).ok()
    }
}

/// What the text in a picture is called.
const NOTE: &[u8] = b"Textures\0";

/// The bytes of a PNG with this many pixels in each row.
pub fn encode(pixels: &[Colour], wide: usize, note: Option<&str>) -> io::Result<Vec<u8>> {
    let mut rows = Vec::with_capacity(pixels.len() * 5);
    for row in pixels.chunks(wide) {
        // Each row begins with how it is packed: as the difference to the pixel before.
        rows.push(1);
        let mut before = [0_u8; 4];
        for now in row {
            rows.extend([0, 1, 2, 3].map(|i| now[i].wrapping_sub(before[i])));
            before = *now;
        }
    }
    let mut packed = ZlibEncoder::new(Vec::new(), Compression::default());
    packed.write_all(&rows)?;
    let [wide, high] = [wide, pixels.len() / wide].map(|side| (side as u32).to_be_bytes());
    // Eight bits each of red, green, blue and how solid it is.
    let head = [&wide[..], &high, &[8, 6, 0, 0, 0]].concat();
    let note = note.map(|note| [NOTE, note.as_bytes()].concat());
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    for (kind, data) in [
        (b"IHDR", Some(head)),
        (b"tEXt", note),
        (b"IDAT", Some(packed.finish()?)),
        (b"IEND", Some(Vec::new())),
    ] {
        let Some(data) = data else { continue };
        png.extend((data.len() as u32).to_be_bytes());
        let start = png.len();
        png.extend(kind);
        png.extend(data);
        let mut sum = Crc::new();
        sum.update(&png[start..]);
        png.extend(sum.sum().to_be_bytes());
    }
    Ok(png)
}

/// The note in a picture that `draw` made.
pub fn note(png: &[u8]) -> Option<&str> {
    // After the first eight bytes, and the 25 of the size.
    let (size, rest) = png.get(33..)?.split_first_chunk()?;
    let rest = rest.strip_prefix(b"tEXt")?;
    let text = rest.get(..u32::from_be_bytes(*size).try_into().ok()?)?;
    str::from_utf8(text.strip_prefix(NOTE)?).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draw(shapes: &[Shape]) -> Option<Vec<u8>> {
        super::draw(shapes, &vec![None; shapes.len()], "")
    }

    fn plates(count: usize) -> Shape {
        Shape {
            points: vec![[-10., 0., 0.], [10., 0., 0.], [0., 0., 20.]],
            normals: Vec::new(),
            triangles: vec![[0, 1, 2]; count],
            ..Shape::default()
        }
    }

    #[test]
    fn too_much_is_not_drawn() {
        assert!(draw(&[plates(20)]).is_some());
        let start = std::time::Instant::now();
        assert!(draw(&[plates(1_000_000)]).is_none());
        assert!(start.elapsed().as_secs() < 30);
        assert!(draw(&[]).is_none());
        assert!(draw(&[plates(0)]).is_none());
    }

    /// Whatever comes first in the mesh.
    #[test]
    fn only_what_is_in_front_is_seen() {
        let front = || plates(1);
        let alone = draw(&[front()]).unwrap();
        let behind = || Shape {
            points: vec![[-5., -9., 2.], [5., -5., 2.], [-4., -7., 9.]],
            ..plates(1)
        };
        assert!(alone == draw(&[front(), behind()]).unwrap());
        assert!(alone == draw(&[behind(), front()]).unwrap());
    }

    #[test]
    fn knows_how_much_is_bare() {
        let plate = |y: f32, z: [f32; 2], skin| Shape {
            points: vec![
                [20., y, z[0]],
                [-20., y, z[0]],
                [20., y, z[1]],
                [-20., y, z[1]],
            ],
            triangles: vec![[0, 1, 2], [1, 3, 2]],
            skin,
            ..Shape::default()
        };
        let share = |shapes: &[Shape]| {
            let bare = bare(shapes, &vec![None; shapes.len()]);
            bare.map(|bare| (bare * 100.).round())
        };
        let (coat, legs) = (plate(0., [40., 100.], false), plate(0., [0., 40.], true));
        assert_eq!(share(&[coat, legs]), Some(40.));
        // The body below a coat is covered, in whatever order they come.
        let body = || plate(-1., [20., 100.], true);
        let coat = || plate(0., [0., 100.], false);
        assert!(share(&[coat(), body()]) < Some(3.));
        assert!(share(&[body(), coat()]) < Some(3.));
        assert_eq!(share(&[body()]), Some(100.));
        assert_eq!(share(&[coat()]), Some(0.));
        assert_eq!(share(&[]), None);
        // But not below one that is all holes.
        let file = crate::made_nif::dds(b"BGRA", [1, 1], 1, &[9, 9, 9, 0]);
        let clear = Texture::read(&mut std::io::Cursor::new(file), 64).unwrap();
        let net = Shape {
            on_texture: vec![[0.; 2]; 4],
            hole: Some(9),
            ..coat()
        };
        assert_eq!(bare(&[net, body()], &[Some(&clear), None]), Some(1.));
    }

    /// Red on the left and green on the right, with holes in the green part.
    #[test]
    fn a_texture_gives_colours_and_holes() {
        let pixels = [[0, 0, 60, 255], [0, 200, 0, 9]].concat();
        let file = crate::made_nif::dds(b"BGRA", [2, 1], 1, &pixels);
        let texture = Texture::read(&mut std::io::Cursor::new(file), 256).unwrap();
        // The front looks at us, so its left is on our right.
        let mut plate = Shape {
            points: vec![
                [20., 0., 0.],
                [-20., 0., 0.],
                [20., 0., 40.],
                [-20., 0., 40.],
            ],
            triangles: vec![[0, 1, 2], [1, 3, 2]],
            on_texture: vec![[0., 0.], [1., 0.], [0., 1.], [1., 1.]],
            ..Shape::default()
        };
        let all = |shape: &Shape| {
            let png = super::draw(std::slice::from_ref(shape), &[Some(&texture)], "a|1\nb|2");
            let png = png.unwrap();
            assert_eq!(note(&png), Some("a|1\nb|2"));
            crate::made_nif::pixels(&png)
        };
        let is_red = |[red, green, blue, _]: [u8; 4]| red > 60 && green == 0 && blue == 0;
        let is_green = |[red, green, blue, _]: [u8; 4]| red == 0 && green > 90 && blue == 0;
        let picture = all(&plate);
        assert!(is_red(picture[128][60]) && is_green(picture[128][196]));
        plate.hole = Some(8);
        assert!(all(&plate) == picture);
        plate.hole = Some(9);
        let picture = all(&plate);
        assert!(is_red(picture[128][60]));
        assert_eq!(picture[128][196][3], 0);
        // What is behind the hole is seen.
        let behind = Shape {
            points: plate
                .points
                .iter()
                .map(|[x, y, z]| [*x, y - 9., *z])
                .collect(),
            on_texture: Vec::new(),
            texture: String::new(),
            hole: None,
            normals: Vec::new(),
            triangles: plate.triangles.clone(),
            skin: false,
        };
        let both = super::draw(&[plate, behind], &[Some(&texture), None], "").unwrap();
        let [red, green, blue, solid] = crate::made_nif::pixels(&both)[128][190];
        assert!(red == green && green == blue && red > 60 && solid == 255);
        for end in [0, 20, 33, 36, 41, 49] {
            assert_eq!(note(&both[..end]), None);
        }
    }

    /// Without directions in the mesh, the triangle itself says how light it is.
    #[test]
    fn light_comes_from_the_front() {
        let to_us = flat([[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]]);
        let aside = flat([[0., 0., 0.], [0., 0., 1.], [0., 1., 0.]]);
        assert!(light(to_us) > light(aside));
        // The other side of it is as light.
        assert_eq!(light(to_us), light(to_us.map(|part| -part)));
    }
}
