//! What a mesh says about itself: shapes, bones, textures and its file with morphs. The points of
//! the mesh are only counted, but for the surface of a body.
use std::collections::HashMap;

#[derive(Debug, Default, PartialEq)]
pub struct Mesh {
    /// 83 for Skyrim of 2011, 100 for the Special Edition.
    pub version: u32,
    pub shapes: Vec<String>,
    /// All nodes. In a skeleton these are the bones.
    pub nodes: Vec<String>,
    /// The nodes that move the mesh.
    pub bones: Vec<String>,
    /// The number of points for each part, in the Special Edition only.
    pub points: Vec<u32>,
    /// Colour and normal map of each material. The other maps may be missing without harm.
    pub textures: Vec<String>,
    /// The file with the morphs, below `meshes`.
    pub morphs: Option<String>,
}

/// Reads from the front. `None` as soon as the file is too short.
struct Bytes<'a>(&'a [u8]);

impl<'a> Bytes<'a> {
    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let (now, rest) = self.0.split_at_checked(count)?;
        self.0 = rest;
        Some(now)
    }

    fn u8(&mut self) -> Option<usize> {
        Some(self.take(1)?[0].into())
    }

    fn u16(&mut self) -> Option<usize> {
        Some(u16::from_le_bytes(self.take(2)?.try_into().ok()?).into())
    }

    fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }

    fn size(&mut self) -> Option<usize> {
        self.u32()?.try_into().ok()
    }

    fn point(&mut self) -> Option<Point> {
        let mut next = || self.u32().map(f32::from_bits);
        Some([next()?, next()?, next()?])
    }

    fn text(&mut self, length: usize) -> Option<String> {
        let text = String::from_utf8_lossy(self.take(length)?);
        Some(text.trim_end_matches('\0').to_owned())
    }

    fn long_text(&mut self) -> Option<String> {
        let length = self.size()?;
        self.text(length)
    }
}

/// The parts of a mesh, before anybody knows what they mean.
struct Blocks<'a> {
    version: u32,
    /// The kind of each, and what is in it.
    all: Vec<(String, &'a [u8])>,
    texts: Vec<String>,
}

/// `None` if it is no mesh of Skyrim or damaged.
fn blocks(file: &[u8]) -> Option<Blocks<'_>> {
    let line = file.iter().position(|b| *b == b'\n')?;
    if !file[..line].ends_with(b"Version 20.2.0.7") {
        return None;
    }
    let mut bytes = Bytes(&file[line + 1..]);
    bytes.take(4 + 1 + 4)?;
    let count = bytes.size()?;
    let version = bytes.u32()?;
    for _ in 0..3 {
        let length = bytes.u8()?;
        bytes.take(length)?;
    }
    let kinds = bytes.u16()?;
    let kinds: Vec<_> = (0..kinds)
        .map(|_| bytes.long_text())
        .collect::<Option<_>>()?;
    let kind_of: Vec<_> = (0..count).map(|_| bytes.u16()).collect::<Option<_>>()?;
    let sizes: Vec<_> = (0..count).map(|_| bytes.size()).collect::<Option<_>>()?;
    let texts = bytes.size()?;
    bytes.take(4)?;
    let texts: Vec<_> = (0..texts)
        .map(|_| bytes.long_text())
        .collect::<Option<_>>()?;
    let groups = bytes.size()?;
    bytes.take(groups.checked_mul(4)?)?;

    let mut all = Vec::new();
    for (kind, size) in kind_of.into_iter().zip(sizes) {
        // The highest bit is a mark for physics.
        all.push((kinds.get(kind & 0x7fff)?.clone(), bytes.take(size)?));
    }
    Some(Blocks {
        version,
        all,
        texts,
    })
}

/// `None` if it is no mesh of Skyrim or damaged.
pub fn read(file: &[u8]) -> Option<Mesh> {
    // A block names others by their number, so all have to be known first.
    let Blocks {
        version,
        all: blocks,
        texts,
    } = blocks(file)?;
    let mut mesh = Mesh {
        version,
        ..Mesh::default()
    };
    let text = |at: u32| texts.get(at as usize).cloned().unwrap_or_default();
    let name = |block: &[u8]| Some(text(Bytes(block).u32()?));
    for (kind, block) in &blocks {
        let mut bytes = Bytes(block);
        match kind.as_str() {
            "NiTriShape" | "NiTriStrips" | "BSTriShape" | "BSDynamicTriShape"
            | "BSSubIndexTriShape" => mesh.shapes.push(name(block)?),
            "NiSkinInstance" | "BSDismemberSkinInstance" => {
                bytes.take(12)?;
                for _ in 0..bytes.u32()? {
                    let (_, bone) = blocks.get(bytes.size()?)?;
                    mesh.bones.push(name(bone)?);
                }
            }
            "NiSkinPartition" if mesh.version == 100 => {
                bytes.take(4)?;
                mesh.points
                    .push(bytes.u32()?.checked_div(bytes.u32()?).unwrap_or(0));
            }
            "BSShaderTextureSet" => {
                for _ in 0..bytes.u32()?.min(2) {
                    let texture = bytes.long_text()?;
                    if !texture.is_empty() {
                        mesh.textures.push(texture);
                    }
                }
            }
            "NiStringExtraData" if name(block)? == "BODYTRI" => {
                bytes.take(4)?;
                mesh.morphs = Some(text(bytes.u32()?));
            }
            kind if kind.ends_with("Node") => mesh.nodes.push(name(block)?),
            _ => (),
        }
    }
    Some(mesh)
}

/// The shapes in a file with morphs, each with the names of its morphs.
pub fn read_morphs(file: &[u8]) -> Option<Vec<(String, Vec<String>)>> {
    let mut bytes = Bytes(file.strip_prefix(b"PIRT")?);
    let shapes = bytes.u16()?;
    let mut all = Vec::new();
    for _ in 0..shapes {
        let length = bytes.u8()?;
        let shape = bytes.text(length)?;
        let mut names = Vec::new();
        for _ in 0..bytes.u16()? {
            let length = bytes.u8()?;
            names.push(bytes.text(length)?);
            bytes.take(4)?;
            // For each point its number and how far it moves.
            let points = bytes.u16()?;
            bytes.take(points * 8)?;
        }
        all.push((shape, names));
    }
    Some(all)
}

pub type Point = [f32; 3];

/// The points of a body and its triangles.
pub struct Surface {
    pub points: Vec<Point>,
    /// Where each point is on the texture, from 0 to 1. Empty if the mesh does not say it.
    pub on_texture: Vec<[f32; 2]>,
    pub triangles: Vec<[u16; 3]>,
}

/// The body of all adult women or men, for somebody heavy.
pub fn body_of(female: bool) -> String {
    of_adults(female, "body_1")
}

/// What belongs to that body: the hands, the feet and the head.
pub fn parts_of(female: bool) -> [String; 3] {
    ["hands_1", "feet_1", "head"].map(|part| of_adults(female, part))
}

fn of_adults(female: bool, part: &str) -> String {
    let word = if female { "female" } else { "male" };
    format!("meshes\\actors\\character\\character assets\\{word}{part}.nif")
}

/// That of the largest shape with bones, in a mesh for the Special Edition. The layout is the public
/// description of the NifTools project, nif.xml.
pub fn surface(file: &[u8]) -> Option<Surface> {
    let blocks = blocks(file)?;
    let parts = blocks
        .all
        .iter()
        .filter(|(kind, _)| kind == "NiSkinPartition");
    let all = parts.filter_map(|(_, block)| surface_of(block, &blocks.all));
    let largest = all.max_by_key(|surface| surface.points.len())?;
    let count = largest.points.len();
    let mut corners = largest.triangles.iter().flatten();
    let is_whole = corners.all(|at| usize::from(*at) < count);
    let mut numbers = largest.points.iter().flatten();
    (is_whole && numbers.all(|number| number.abs() < 10_000.)).then_some(largest)
}

/// The places of this many points in a shape that can change while somebody speaks, such as a head. They are the last
/// thing in it: four numbers each, and before them how many bytes that is.
fn moving(block: &[u8], count: usize) -> Option<Vec<Point>> {
    let size = count.checked_mul(16)?;
    let mut bytes = Bytes(block.get(block.len().checked_sub(size + 4)?..)?);
    (bytes.size()? == size).then_some(())?;
    let all = bytes.0.as_chunks::<16>().0.iter();
    all.map(|point| Bytes(point).point()).collect()
}

fn surface_of(block: &[u8], others: &[(String, &[u8])]) -> Option<Surface> {
    let mut bytes = Bytes(block);
    let count = bytes.u32()?;
    let (length, size) = (bytes.size()?, bytes.size()?);
    let about = bytes.take(8)?;
    if size == 0 {
        return None;
    }
    let all = bytes.take(length)?.chunks_exact(size);
    // Whether each point begins with its place.
    let points: Vec<_> = if about[5] & 0x10 == 0 {
        let mut others = others
            .iter()
            .filter(|(kind, _)| kind == "BSDynamicTriShape");
        others.find_map(|(_, block)| moving(block, all.len()))?
    } else if size < 12 {
        return None;
    } else {
        let points = all.clone().map(|point| Bytes(point).point());
        points.collect::<Option<_>>()?
    };
    let at = usize::from(about[1] & 0xF) * 4;
    let has_texture = about[5] & 0x20 != 0;
    let place = |point: &[u8]| {
        let [a, b, c, d] = *point.get(at..at + 4)?.first_chunk()?;
        Some([[a, b], [c, d]].map(|half| from_half(u16::from_le_bytes(half))))
    };
    let on_texture = all.filter(|_| has_texture).map(place);
    let on_texture = on_texture.collect::<Option<_>>()?;
    let mut triangles = Vec::new();
    for _ in 0..count {
        let mut next = || bytes.u16();
        let [own, corners, bones] = [next()?, next()? * 3, next()?];
        let [strips, weights] = [next()?, next()?];
        bytes.take(bones * 2)?;
        for size in [2, 4 * weights] {
            let is_there = bytes.u8()? != 0;
            bytes.take(if is_there { own * size } else { 0 })?;
        }
        let lengths: Option<Vec<_>> = (0..strips).map(|_| bytes.u16()).collect();
        let in_strips: usize = lengths?.iter().sum();
        if bytes.u8()? != 0 {
            bytes.take(2 * if strips > 0 { in_strips } else { corners })?;
        }
        let is_there = bytes.u8()? != 0;
        bytes.take(if is_there { own * weights } else { 0 })?;
        bytes.take(2 + 8)?;
        // These count the points of the whole shape, and those before only the own ones.
        let corners = bytes.take(corners * 2)?.as_chunks().0.iter();
        let corners: Vec<_> = corners.map(|two| u16::from_le_bytes(*two)).collect();
        triangles.extend_from_slice(corners.as_chunks().0);
    }
    Some(Surface {
        points,
        on_texture,
        triangles,
    })
}

/// A number of 16 bits, as graphics cards have them.
pub fn from_half(half: u16) -> f32 {
    let (power, rest) = (
        i32::from(half >> 10 & 0x1F),
        f32::from(half & 0x3FF) / 1024.,
    );
    let size = match power {
        0 => rest * 2_f32.powi(-14),
        _ => (1. + rest) * 2_f32.powi(power - 15),
    };
    if half >> 15 == 0 { size } else { -size }
}

/// How far a morph moves each point, by the number of the point.
pub type Moves = Vec<(u16, Point)>;

/// The morphs of the shape with the most points in a file with morphs, by their names in lower case.
pub fn moves(file: &[u8]) -> Option<HashMap<String, Moves>> {
    let mut bytes = Bytes(file.strip_prefix(b"PIRT")?);
    let shapes = bytes.u16()?;
    let mut largest = (0, HashMap::new());
    for _ in 0..shapes {
        let length = bytes.u8()?;
        bytes.take(length)?;
        let mut all = HashMap::new();
        let mut last = 0;
        for _ in 0..bytes.u16()? {
            let length = bytes.u8()?;
            let name = bytes.text(length)?.to_lowercase();
            let share = f32::from_bits(bytes.u32()?);
            let count = bytes.u16()?;
            let points = bytes.take(count * 8)?.as_chunks().0.iter();
            let points = points.map(|[a, b, x @ .., g, h]: &[u8; 8]| {
                let [c, d, e, f] = *x;
                let far = [[c, d], [e, f], [*g, *h]].map(i16::from_le_bytes);
                let far = far.map(|far| f32::from(far) * share);
                (u16::from_le_bytes([*a, *b]), far)
            });
            let points: Vec<_> = points.collect();
            last = points
                .iter()
                .map(|(at, _)| usize::from(*at) + 1)
                .fold(last, usize::max);
            all.insert(name, points);
        }
        if last > largest.0 {
            largest = (last, all);
        }
    }
    Some(largest.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_head_has_its_points_in_the_shape() {
        let places = [[0., 1., 2.], [3., 4., 5.], [6., 7., 8.]];
        let mut shape = vec![9; 40];
        shape.extend(48_u32.to_le_bytes());
        for [x, y, z] in places {
            shape.extend([x, y, z, 0_f32].into_iter().flat_map(f32::to_le_bytes));
        }
        // One part of three points with eight bytes each, none of them a place.
        let mut part: Vec<u8> = [1_u32, 24, 8]
            .into_iter()
            .flat_map(u32::to_le_bytes)
            .collect();
        part.extend([0; 8 + 24]);
        part.extend([3_u16, 1, 0, 0, 0].into_iter().flat_map(u16::to_le_bytes));
        part.extend([0; 4 + 10]);
        part.extend([0_u16, 1, 2].into_iter().flat_map(u16::to_le_bytes));
        let named = |kind: &str| (kind.to_owned(), &shape[..]);
        let found = surface_of(&part, &[named("NiNode"), named("BSDynamicTriShape")]).unwrap();
        assert_eq!(found.points, places);
        assert_eq!(found.triangles, [[0, 1, 2]]);
        assert!(surface_of(&part, &[named("NiNode")]).is_none());
        let short = ("BSDynamicTriShape".to_owned(), &shape[..60]);
        assert!(surface_of(&part, &[short]).is_none());
    }
}
