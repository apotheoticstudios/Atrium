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
    post(2)
}

/// The same, but this high. It stands lower for that.
pub fn post(high: i16) -> Vec<u8> {
    let shorts = |all: &[u16]| all.iter().flat_map(|n| n.to_le_bytes()).collect::<Vec<_>>();
    let mut bytes = numbers(&[1, 8 * 16, 16]);
    // Four numbers for each point, of which the first three are its place.
    bytes.extend([4, 0, 0, 0, 0, 0x10, 0, 0]);
    for [x, y, z] in CORNERS {
        let z = if z == 59 { 61 - high } else { z };
        let place = [x, y, z].map(|n| f32::from(n).to_bits());
        bytes.extend(numbers(&[place[0], place[1], place[2], 7]));
    }
    // One part with 8 points, 10 triangles and one bone.
    bytes.extend(shorts(&[8, 10, 1, 0, 4, 0]));
    // Its own numbers for the points are the other way round, and only the last ones count.
    bytes.push(1);
    bytes.extend(shorts(&[7, 6, 5, 4, 3, 2, 1, 0]));
    bytes.push(1);
    bytes.extend([0; 8 * 4 * 4]);
    bytes.push(1);
    bytes.extend(shorts(&[0; 30]));
    bytes.push(1);
    bytes.extend([0; 8 * 4 + 2 + 8]);
    bytes.extend(shorts(SIDES.as_flattened()));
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
