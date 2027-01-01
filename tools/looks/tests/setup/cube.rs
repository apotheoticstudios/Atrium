//! A body for tests that is a cube, and its morphs.
use super::mesh::numbers;

/// The corners of a cube with sides of 2, far above the ground.
const CORNERS: [[i16; 3]; 8] = [
    [-1, -1, 59],
    [1, -1, 59],
    [-1, 1, 59],
    [1, 1, 59],
    [-1, -1, 61],
    [1, -1, 61],
    [-1, 1, 61],
    [1, 1, 61],
];
/// Seen from the outside. It is open at the top, as a body at the neck.
const SIDES: [[u16; 3]; 10] = [
    [0, 2, 1],
    [1, 2, 3],
    [0, 1, 4],
    [1, 5, 4],
    [2, 6, 3],
    [3, 6, 7],
    [0, 4, 2],
    [2, 4, 6],
    [1, 3, 5],
    [3, 7, 5],
];

/// A cube as the Special Edition keeps it.
pub fn cube() -> Vec<u8> {
    mesh(&CORNERS.map(|corner| corner.map(f32::from)), &SIDES)
}

/// The same, built with so much of `Wide`, see `wider`.
pub fn built(wide: f32) -> Vec<u8> {
    let points = CORNERS.map(|[x, y, z]| {
        let more = if z == 59 { 1. + wide } else { 1. };
        [f32::from(x) * more, y.into(), z.into()]
    });
    mesh(&points, &SIDES)
}

/// Not a body either, only a box for its trunk, its legs and its arms. They are 20 high together, and the cube
/// is the upper end. The first points are the lower end of the trunk, so `wider` makes wider hips.
pub fn body() -> Vec<u8> {
    body_of(1.)
}

/// The same with a trunk that goes this far to both sides.
pub fn body_of(wide: f32) -> Vec<u8> {
    let mut all = vec![[[-wide, wide], [-1., 1.], [51.25, 61.]]];
    for [from, to] in [[0.3, 1.3], [-1.3, -0.3]] {
        all.push([[from, to], [-0.6, 1.], [41., 51.25]]);
    }
    for [from, to] in [[2., 3.], [-3., -2.]] {
        all.push([[from, to], [-0.5, 0.5], [52.75, 60.25]]);
    }
    let corner = |[x, y, z]: [[f32; 2]; 3], at: usize| [x[at & 1], y[at >> 1 & 1], z[at >> 2]];
    let points: Vec<_> = all
        .iter()
        .flat_map(|one| (0..8).map(|at| corner(*one, at)))
        .collect();
    let sides = (0..all.len() as u16).flat_map(|n| SIDES.map(|side| side.map(|at| at + n * 8)));
    mesh(&points, &sides.collect::<Vec<_>>())
}

fn mesh(points: &[[f32; 3]], sides: &[[u16; 3]]) -> Vec<u8> {
    let shorts = |all: &[u16]| all.iter().flat_map(|n| n.to_le_bytes()).collect::<Vec<_>>();
    let count = points.len();
    let mut bytes = numbers(&[1, count as u32 * 16, 16]);
    // Four numbers for each point, of which the first three are its place.
    bytes.extend([4, 0, 0, 0, 0, 0x10, 0, 0]);
    for point in points {
        let place = point.map(f32::to_bits);
        bytes.extend(numbers(&[place[0], place[1], place[2], 7]));
    }
    // One part with all points and triangles and one bone.
    bytes.extend(shorts(&[count as u16, sides.len() as u16, 1, 0, 4, 0]));
    // Its own numbers for the points are the other way round, and only the last ones count.
    bytes.push(1);
    bytes.extend(shorts(&(0..count as u16).rev().collect::<Vec<_>>()));
    bytes.push(1);
    bytes.extend(vec![0; count * 4 * 4]);
    bytes.push(1);
    bytes.extend(shorts(&vec![0; sides.len() * 3]));
    bytes.push(1);
    bytes.extend(vec![0; count * 4 + 2 + 8]);
    bytes.extend(shorts(sides.as_flattened()));
    bytes
}

/// Morphs for a cube: `Wide` makes it twice as wide below.
pub fn wider(shape: &str) -> Vec<u8> {
    let mut file = b"PIRT\x02\0\x05Small\x01\0\x04Wide".to_vec();
    file.extend(numbers(&[1_f32.to_bits()]));
    file.extend([1, 0, 0, 0, 90, 0, 90, 0, 90, 0]);
    file.push(shape.len() as u8);
    file.extend(shape.bytes());
    file.extend(b"\x01\0\x04Wide");
    file.extend(numbers(&[0.001_f32.to_bits()]));
    file.extend([4, 0]);
    for (at, [x, ..]) in CORNERS.iter().enumerate().take(4) {
        file.extend((at as u16).to_le_bytes());
        file.extend((x * 1000).to_le_bytes());
        file.extend([0; 4]);
    }
    file
}
