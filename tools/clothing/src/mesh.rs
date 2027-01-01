//! The clothes in a mesh, as triangles. Shapes that are a body are left out. The game reads meshes
//! of the Special Edition, and many of the older Skyrim, which mods still bring.
//!
//! The layout is the public description of the NifTools project, nif.xml.
use crate::types::{is_intimate, is_private};
use std::collections::HashMap;

pub type Point = [f32; 3];

/// A part of the clothes, as it is on somebody who stands still: the front looks along Y, and Z is
/// up.
#[derive(Debug, Default)]
pub struct Shape {
    pub points: Vec<Point>,
    /// The direction of the surface at each point.
    pub normals: Vec<Point>,
    pub triangles: Vec<[u16; 3]>,
    /// The place on the texture for each point.
    pub on_texture: Vec<[f32; 2]>,
    /// The file with the colours, as `textures\\...` in lower case. Empty if there is none.
    pub texture: String,
    /// Nobody sees what is not more solid than this, of 255.
    pub hole: Option<u8>,
    /// It is a part of the body, and no clothes.
    pub skin: bool,
    /// It is underwear, of the body itself or to wear.
    pub layer: bool,
    /// It has the name of a part of the body, but textures of clothes. Not if it is called "Body" and
    /// is too small for one.
    pub named_as_body: bool,
}

/// Nothing real has more, and a damaged file could say anything.
const MOST_BLOCKS: usize = 10_000;
const MOST_BONES: usize = 1000;
/// How deep nodes can be in each other.
const DEEPEST: usize = 100;

/// Names of the bodies that people put clothes on, in lower case.
const BODIES: [&str; 11] = [
    "3ba",
    "3bbb",
    "cbbe",
    "unp",
    "uunp",
    "bhunp",
    "ube",
    "himbo",
    "tbd",
    "sos",
    "baseshape",
];
/// Armour is called like this too, so then the textures decide.
const PARTS: [&str; 6] = ["body", "hands", "feet", "head", "face", "skin"];
const CLOTHES: [&str; 6] = ["armor", "armour", "cloth", "outfit", "robe", "dress"];
/// From the lowest to the highest point. A body has more than 100, and more than this also if the
/// part in the boots is cut off.
const LEAST_OF_A_BODY: f32 = 60.;
/// How files with the skin of people begin, in lower case.
const SKINS: [&str; 8] = [
    "femalebody",
    "malebody",
    "femalehands",
    "malehands",
    "femalefeet",
    "malefeet",
    "femalehead",
    "malehead",
];

/// `None` if the mesh is damaged or is not one of Skyrim. Only the clothes, without the body in them
/// and the underwear that it brings, so the list can be empty. Some parts can have other textures.
pub fn clothes(file: &[u8], recoloured: &[(String, String)]) -> Option<Vec<Shape>> {
    let mesh = Mesh::read(file)?;
    let is_seen = |at: &usize| mesh.name_of(*at).is_some_and(|name| !is_intimate(&name));
    let shapes = (0..mesh.blocks.len()).filter(is_seen);
    let shapes = shapes.filter_map(|at| mesh.shape(at, recoloured, false));
    Some(shapes.filter(|shape| !shape.triangles.is_empty()).collect())
}

/// The same with the parts of the body, only to know how much of it the clothes cover. What is
/// below clothes does not count.
pub fn with_skin(file: &[u8], recoloured: &[(String, String)]) -> Option<Vec<Shape>> {
    let mesh = Mesh::read(file)?;
    let all = 0..mesh.blocks.len();
    let is_seen = |at: &usize| mesh.name_of(*at).is_some_and(|name| !is_below(&name));
    let shapes = all.filter(is_seen);
    let shapes = shapes.filter_map(|at| mesh.shape(at, recoloured, true));
    let is_seen = |shape: &Shape| !shape.layer && !shape.triangles.is_empty();
    Some(shapes.filter(is_seen).collect())
}

/// The parts of a body that a name has in it.
fn parts_in(name: &str) -> impl Iterator<Item = &str> {
    let words = name.split(|letter: char| !letter.is_alphanumeric());
    let words = words.map(|word| word.trim_end_matches(char::is_numeric));
    words.filter(|word| PARTS.contains(word))
}

fn height(points: &[Point]) -> f32 {
    let heights = points.iter().map(|point| point[2]);
    let (low, high) = heights.fold((f32::MAX, f32::MIN), |(low, high), at| {
        (low.min(at), high.max(at))
    });
    high - low
}

/// Modders make armour of what was underwear in the game, and keep that name.
fn is_below(name: &str) -> bool {
    is_private(name) && !name.contains("underwear")
}

/// Reads from the front, and gives nothing after the end.
#[derive(Clone, Copy)]
struct Bytes<'a>(&'a [u8]);

impl<'a> Bytes<'a> {
    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let (now, rest) = self.0.split_at_checked(count)?;
        self.0 = rest;
        Some(now)
    }

    /// As many as there should be, with this size.
    fn each(&mut self, count: usize, size: usize) -> Option<&'a [u8]> {
        self.take(count.checked_mul(size)?)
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

    fn f32(&mut self) -> Option<f32> {
        self.u32().map(f32::from_bits)
    }

    fn point(&mut self) -> Option<Point> {
        Some([self.f32()?, self.f32()?, self.f32()?])
    }

    fn text(&mut self) -> Option<&'a [u8]> {
        let length = self.size()?;
        self.take(length)
    }
}

/// Turns, makes larger and moves, in this order.
#[derive(Clone, Copy, Debug)]
struct Move {
    turn: [Point; 3],
    to: Point,
    scale: f32,
}

impl Move {
    const NONE: Self = Self {
        turn: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
        to: [0.; 3],
        scale: 1.,
    };

    fn turned(&self, point: Point) -> Point {
        self.turn.map(|row| dot(row, point))
    }

    fn of(&self, point: Point) -> Point {
        let turned = self.turned(point);
        [0, 1, 2].map(|i| turned[i] * self.scale + self.to[i])
    }

    /// First the other one, then this.
    fn after(&self, first: &Self) -> Self {
        let column = |i: usize| self.turned([first.turn[0][i], first.turn[1][i], first.turn[2][i]]);
        let columns = [0, 1, 2].map(column);
        Self {
            turn: [0, 1, 2].map(|row| [0, 1, 2].map(|i| columns[i][row])),
            to: self.of(first.to),
            scale: self.scale * first.scale,
        }
    }

    /// If both bring a point near the body to nearly the same place.
    fn is_like(&self, other: &Self) -> bool {
        [[0., 0., 0.], [30., 0., 60.], [0., 30., 120.]]
            .iter()
            .all(|point| {
                let (a, b) = (self.of(*point), other.of(*point));
                (0..3).all(|i| (a[i] - b[i]).abs() < 1.)
            })
    }
}

pub fn dot(a: Point, b: Point) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// What nodes and shapes begin with.
struct Object<'a> {
    name: String,
    hidden: bool,
    place: Move,
    rest: Bytes<'a>,
}

struct Mesh<'a> {
    /// The kind of each and what is in it.
    blocks: Vec<(&'a [u8], &'a [u8])>,
    texts: Vec<&'a [u8]>,
    /// The node that each one is in.
    parents: HashMap<usize, usize>,
}

impl<'a> Mesh<'a> {
    fn read(file: &'a [u8]) -> Option<Self> {
        let line = file.iter().take(100).position(|byte| *byte == b'\n')?;
        let mut bytes = Bytes(&file[line + 1..]);
        let (version, _, user) = (bytes.u32()?, bytes.u8()?, bytes.u32()?);
        let (count, stream) = (bytes.size()?, bytes.u32()?);
        if (version, user) != (0x1402_0007, 12)
            || ![83, 100].contains(&stream)
            || count > MOST_BLOCKS
        {
            return None;
        }
        for _ in 0..3 {
            let length = bytes.u8()?;
            bytes.take(length)?;
        }
        let kinds: Vec<_> = (0..bytes.u16()?)
            .map(|_| bytes.text())
            .collect::<Option<_>>()?;
        let kind_of: Vec<_> = (0..count).map(|_| bytes.u16()).collect::<Option<_>>()?;
        let sizes: Vec<_> = (0..count).map(|_| bytes.size()).collect::<Option<_>>()?;
        let (names, _longest) = (bytes.size()?, bytes.u32()?);
        let texts: Vec<_> = (0..names.min(bytes.0.len()))
            .map(|_| bytes.text())
            .collect::<Option<_>>()?;
        let groups = bytes.size()?;
        bytes.each(groups, 4)?;
        let blocks = kind_of.into_iter().zip(sizes);
        let blocks = blocks.map(|(kind, size)| Some((*kinds.get(kind)?, bytes.take(size)?)));
        let mut mesh = Self {
            blocks: blocks.collect::<Option<_>>()?,
            texts,
            parents: HashMap::new(),
        };
        for (at, (kind, _)) in mesh.blocks.iter().enumerate() {
            if kind.ends_with(b"Node") {
                let mut rest = mesh.object(at)?.rest;
                for _ in 0..rest.u32()? {
                    mesh.parents.insert(rest.size()?, at);
                }
            }
        }
        Some(mesh)
    }

    fn block(&self, at: usize, kind: &[u8]) -> Option<Bytes<'a>> {
        let (own, data) = self.blocks.get(at)?;
        (*own == kind).then_some(Bytes(data))
    }

    fn object(&self, at: usize) -> Option<Object<'a>> {
        let mut bytes = Bytes(self.blocks.get(at)?.1);
        let name = self.name(&mut bytes)?;
        let hidden = bytes.u32()? & 1 != 0;
        let to = bytes.point()?;
        let turn = [bytes.point()?, bytes.point()?, bytes.point()?];
        let scale = bytes.f32()?;
        bytes.u32()?;
        Some(Object {
            name,
            hidden,
            place: Move { turn, to, scale },
            rest: bytes,
        })
    }

    /// Of a shape.
    fn name_of(&self, at: usize) -> Option<String> {
        let (kind, data) = self.blocks.get(at)?;
        let is_shape = kind.ends_with(b"TriShape") || *kind == b"NiTriStrips";
        self.name(&mut Bytes(data)).filter(|_| is_shape)
    }

    /// In lower case. After it come numbers of blocks that do not matter here.
    fn name(&self, bytes: &mut Bytes) -> Option<String> {
        let name = self.texts.get(bytes.size()?).copied().unwrap_or_default();
        let more = bytes.size()?;
        bytes.each(more, 4)?;
        bytes.u32()?;
        Some(String::from_utf8_lossy(name).to_lowercase())
    }

    /// Where something in this node is. `None` if one of the nodes is hidden.
    fn place(&self, at: usize) -> Option<Move> {
        let (mut place, mut next) = (Move::NONE, Some(at));
        for _ in 0..DEEPEST {
            let Some(at) = next else { return Some(place) };
            let object = self.object(at).filter(|object| !object.hidden)?;
            place = object.place.after(&place);
            next = self.parents.get(&at).copied();
        }
        None
    }

    /// `None` if it is no shape, or nobody sees it. A body only counts `with_skin`.
    fn shape(&self, at: usize, recoloured: &[(String, String)], with_skin: bool) -> Option<Shape> {
        let is_old = match self.blocks.get(at)?.0 {
            b"BSTriShape" | b"BSSubIndexTriShape" => false,
            b"NiTriShape" | b"NiTriStrips" => true,
            _ => return None,
        };
        let Object { name, mut rest, .. } = self.object(at)?;
        let mut place = self.place(at)?;
        let data = if is_old { rest.size()? } else { 0 };
        rest.take(if is_old { 0 } else { 16 })?;
        let skin = rest.size()?;
        if is_old {
            let materials = rest.size()?;
            rest.each(materials, 8)?;
            rest.take(4 + 1)?;
        }
        let (shader, holes) = (rest.size()?, rest.size()?);
        let of_plugin = recoloured.iter().find(|(part, _)| *part == name);
        let (texture, [left, top, wide, high], [skin_of_body, layer, named_as_body]) =
            self.look(&name, shader, of_plugin.map(|(_, texture)| texture))?;
        if skin_of_body && !with_skin {
            return None;
        }
        let mut shape = Shape {
            texture,
            hole: self.hole(holes),
            skin: skin_of_body,
            layer,
            named_as_body,
            ..Shape::default()
        };
        if is_old {
            self.old(data, &mut shape)?;
        } else {
            let about = rest.take(8)?;
            let (triangles, points, size) = (rest.u16()?, rest.u16()?, rest.size()?);
            if size > 0 {
                shape.points(about, rest.each(points, vertex_size(about))?)?;
                shape.triangles(rest.each(triangles, 6)?);
            }
        }
        if skin < self.blocks.len() {
            let mut skin = Bytes(self.blocks[skin].1);
            let (data, parts, _root) = (skin.size()?, skin.size()?, skin.u32()?);
            place = self.stands(data, skin)?;
            if shape.points.is_empty() {
                self.parts(parts, &mut shape)?;
            }
        }
        shape
            .points
            .iter_mut()
            .for_each(|point| *point = place.of(*point));
        shape
            .normals
            .iter_mut()
            .for_each(|normal| *normal = place.turned(*normal));
        for [x, y] in &mut shape.on_texture {
            (*x, *y) = (*x * wide + left, *y * high + top);
        }
        // The bottom of a bikini can be called "Body" too.
        if parts_in(&name).all(|part| part == "body") && height(&shape.points) < LEAST_OF_A_BODY {
            shape.named_as_body = false;
        }
        let points = shape.points.len();
        let is_there = |triangle: &[u16; 3]| triangle.iter().all(|at| usize::from(*at) < points);
        let is_number = |point: &Point| point.iter().all(|number| number.abs() < 10_000.);
        let is_whole = shape.triangles.iter().all(is_there) && shape.points.iter().all(is_number);
        is_whole.then_some(shape)
    }

    /// The points and triangles of a mesh of the older Skyrim.
    fn old(&self, at: usize, shape: &mut Shape) -> Option<()> {
        let (kind, data) = self.blocks.get(at)?;
        let mut bytes = Bytes(data);
        bytes.take(4)?;
        let points = bytes.u16()?;
        bytes.take(2)?;
        let vectors = |bytes: &mut Bytes| -> Option<Vec<Point>> {
            let count = if bytes.u8()? != 0 { points } else { 0 };
            (0..count).map(|_| bytes.point()).collect()
        };
        shape.points = vectors(&mut bytes)?;
        let flags = bytes.u16()?;
        bytes.take(4)?;
        shape.normals = vectors(&mut bytes)?;
        let has_more = flags & 0x1000 != 0 && !shape.normals.is_empty();
        bytes.each(if has_more { points } else { 0 }, 24)?;
        bytes.take(16)?;
        let has_colours = bytes.u8()? != 0;
        bytes.each(if has_colours { points } else { 0 }, 16)?;
        for _ in 0..if flags & 1 != 0 { points } else { 0 } {
            shape.on_texture.push([bytes.f32()?, bytes.f32()?]);
        }
        bytes.take(2 + 4)?;
        let triangles = bytes.u16()?;
        if *kind == b"NiTriShapeData" {
            bytes.take(4)?;
            let is_there = bytes.u8()? != 0;
            shape.triangles(bytes.each(if is_there { triangles } else { 0 }, 6)?);
            return Some(());
        }
        // Each corner makes a triangle with the two before it, and every second one is turned.
        let strips = bytes.u16()?;
        let lengths: Vec<_> = (0..strips).map(|_| bytes.u16()).collect::<Option<_>>()?;
        if *kind != b"NiTriStripsData" || bytes.u8()? == 0 {
            return None;
        }
        for length in lengths {
            let corners = bytes.each(length, 2)?.as_chunks().0.iter();
            let corners: Vec<_> = corners.map(|c| u16::from_le_bytes(*c)).collect();
            shape
                .triangles
                .extend(corners.windows(3).map(|c| [c[0], c[1], c[2]]));
        }
        Some(())
    }

    /// From where on somebody sees a part with holes or lace.
    fn hole(&self, at: usize) -> Option<u8> {
        let mut bytes = self.block(at, b"NiAlphaProperty")?;
        self.name(&mut bytes)?;
        let (flags, from) = (bytes.u16()?, bytes.u8()?);
        match flags {
            _ if flags & 0x200 != 0 => u8::try_from(from).ok(),
            _ if flags & 1 != 0 => Some(0x20),
            _ => None,
        }
    }

    /// The texture with the colours, how it lies on this part (what to add to the left and at the
    /// top, and how much smaller it is), if this is a body, if that is its own underwear, and if it has
    /// the name of a part of a body. `None`
    /// for hair, something for intimate parts, or something that nobody sees.
    fn look(
        &self,
        name: &str,
        shader: usize,
        of_plugin: Option<&String>,
    ) -> Option<(String, [f32; 4], [bool; 3])> {
        // Effects such as light and smoke have another kind, and what is for physics has none.
        let mut bytes = self.block(shader, b"BSLightingShaderProperty")?;
        // The tint of a face, of skin and of hair.
        let kind = bytes.u32()?;
        self.name(&mut bytes)?;
        let flags = bytes.u32()?;
        bytes.take(4)?;
        let place = [bytes.f32()?, bytes.f32()?, bytes.f32()?, bytes.f32()?];
        let textures = bytes.size()?;
        bytes.take(12 + 4 + 4)?;
        let is_clear = bytes.f32()? <= 0.;
        const SKIN_TINT: u32 = 1 << 21;
        const HAIR: u32 = 6;
        if kind == HAIR || is_clear || name.starts_with("virtual") {
            return None;
        }
        let mut words = name.split(|letter: char| !letter.is_alphanumeric());
        let mut files = Vec::new();
        if let Some(mut bytes) = self.block(textures, b"BSShaderTextureSet") {
            for _ in 0..bytes.u32()? {
                files.push(below_textures(&String::from_utf8_lossy(bytes.text()?)));
            }
        }
        if let Some(file) = of_plugin {
            files.resize(files.len().max(1), String::new());
            files[0] = below_textures(file);
        }
        let is_of_people = |file: &String| file.contains("actors\\character\\");
        let is_skin = |file: &String| {
            let name = file.rsplit('\\').next().unwrap_or(file);
            // Only skin has these two kinds of maps.
            let is_map = name.ends_with("_msn.dds") || name.ends_with("_sk.dds");
            let is_of_body = SKINS.iter().any(|skin| name.starts_with(skin));
            is_map || is_of_body || is_of_people(file)
        };
        let layer = files.iter().any(|file| is_private(file));
        if files
            .iter()
            .any(|file| is_intimate(file) && !is_of_people(file))
        {
            return None;
        }
        let says = |text: &str| CLOTHES.iter().any(|word| text.contains(word));
        let of_clothes = files.iter().any(|file| says(file));
        let has_body = words.any(|word| BODIES.contains(&word));
        // "UUNP_Outfit" is made on that body.
        let is_body = [4, 5].contains(&kind)
            || flags & SKIN_TINT != 0
            || has_body && !(of_clothes && says(name));
        let is_part = parts_in(name).next().is_some();
        let skin = is_body || is_part && !of_clothes || files.iter().any(is_skin);
        let texture = files.into_iter().next().unwrap_or_default();
        Some((texture, place, [skin, layer, has_body || is_part]))
    }

    /// How the points of a mesh with bones come to their place on somebody who stands still. Each
    /// bone says it, and nearly always all say the same.
    fn stands(&self, data: usize, mut bones: Bytes) -> Option<Move> {
        let mut data = self.block(data, b"NiSkinData")?;
        data.take(52)?;
        let count = data.size()?;
        let has_weights = data.u8()? != 0;
        bones
            .size()
            .filter(|own| *own == count && count <= MOST_BONES)?;
        let mut all = Vec::new();
        for _ in 0..count {
            let turn = [data.point()?, data.point()?, data.point()?];
            let own = Move {
                turn,
                to: data.point()?,
                scale: data.f32()?,
            };
            data.take(16)?;
            let points = data.u16()?;
            data.each(if has_weights { points } else { 0 }, 6)?;
            all.extend(self.place(bones.size()?).map(|bone| bone.after(&own)));
        }
        let most = all
            .iter()
            .max_by_key(|one| all.iter().filter(|other| one.is_like(other)).count());
        Some(most.copied().unwrap_or(Move::NONE))
    }

    /// The points and triangles of a mesh with bones.
    fn parts(&self, at: usize, shape: &mut Shape) -> Option<()> {
        let mut bytes = self.block(at, b"NiSkinPartition")?;
        let count = bytes.u32()?;
        let (size, _each) = (bytes.size()?, bytes.u32()?);
        let about = bytes.take(8)?;
        shape.points(about, bytes.take(size)?)?;
        for _ in 0..count {
            let [points, triangles, bones, strips, weights] = [
                bytes.u16()?,
                bytes.u16()?,
                bytes.u16()?,
                bytes.u16()?,
                bytes.u16()?,
            ];
            bytes.each(bones, 2)?;
            for size in [2, 4 * weights] {
                let there = bytes.u8()? != 0;
                bytes.each(if there { points } else { 0 }, size)?;
            }
            let lengths = bytes.each(strips, 2)?.chunks(2);
            let in_strips: usize = lengths
                .map(|n| usize::from(n[0]) + usize::from(n[1]) * 256)
                .sum();
            if bytes.u8()? != 0 {
                bytes.each(if strips > 0 { in_strips } else { triangles * 3 }, 2)?;
            }
            let there = bytes.u8()? != 0;
            bytes.each(if there { points } else { 0 }, weights)?;
            bytes.take(2 + 8)?;
            // These count the points of the whole shape, and those before only the own ones.
            shape.triangles(bytes.each(triangles, 6)?);
        }
        Some(())
    }
}

/// The path from the Data folder on. Some meshes have one from the computer of who made them.
fn below_textures(file: &str) -> String {
    let file = file.to_lowercase().replace('/', "\\");
    let file = file.trim_end_matches('\0');
    match file.rfind("textures\\") {
        _ if file.is_empty() => String::new(),
        Some(at) => file[at..].into(),
        None => format!("textures\\{}", file.trim_start_matches('\\')),
    }
}

/// A number of two bytes.
fn half(bytes: [u8; 2]) -> f32 {
    let bits = u16::from_le_bytes(bytes);
    let (size, rest) = (
        i32::from(bits >> 10 & 0x1F),
        f32::from(bits & 0x3FF) / 1024.,
    );
    let value = match size {
        0 => rest * 2_f32.powi(-14),
        _ => (1. + rest) * 2_f32.powi(size - 15),
    };
    if bits >> 15 == 0 { value } else { -value }
}

/// How many bytes a point has. This is in the lowest bits, as a number of four bytes.
fn vertex_size(about: &[u8]) -> usize {
    usize::from(about[0] & 0xF) * 4
}

impl Shape {
    fn points(&mut self, about: &[u8], bytes: &[u8]) -> Option<()> {
        let size = vertex_size(about);
        let flags = usize::from(about[5] >> 4) | usize::from(about[6]) << 4;
        let normal = usize::from(about[2] & 0xF) * 4;
        let on_texture = usize::from(about[1] & 0xF) * 4;
        let (has_place, has_normal) = (flags & 0x1 != 0, flags & 0x8 != 0);
        let has_texture = flags & 0x2 != 0;
        if !has_place
            || size < 12
            || has_normal && normal + 3 > size
            || has_texture && on_texture + 4 > size
        {
            return None;
        }
        for bytes in bytes.chunks_exact(size) {
            self.points.push(Bytes(bytes).point()?);
            if has_texture {
                let part = |at| half([bytes[on_texture + at], bytes[on_texture + at + 1]]);
                self.on_texture.push([part(0), part(2)]);
            }
            if has_normal {
                let part = |i| f32::from(bytes[normal + i]) / 127.5 - 1.;
                self.normals.push([0, 1, 2].map(part));
            }
        }
        Some(())
    }

    fn triangles(&mut self, bytes: &[u8]) {
        let triangles = bytes.as_chunks().0.iter();
        let corners = |[a, b, c, d, e, f]: &[u8; 6]| [[*a, *b], [*c, *d], [*e, *f]];
        self.triangles
            .extend(triangles.map(|three| corners(three).map(u16::from_le_bytes)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::made_nif::{COAT, Form, Plate, hung, nif};

    const FORMS: [Form; 5] = [
        Form::Plain,
        Form::Bones,
        Form::Old,
        Form::OldBones,
        Form::OldStrips,
    ];

    /// How many shapes are left.
    fn left(plate: Plate) -> usize {
        clothes(&nif(&[plate]), &[]).unwrap().len()
    }

    #[test]
    fn reads_all_forms_of_a_mesh() {
        for form in FORMS {
            let shapes = clothes(&nif(&[Plate { form, ..COAT }]), &[]).unwrap();
            let [shape] = &shapes[..] else {
                panic!("{form:?}: {shapes:?}");
            };
            assert_eq!(shape.triangles.len(), 2, "{form:?}");
            assert!(
                shape.normals.iter().all(|normal| normal[1] > 0.9),
                "{form:?}"
            );
            let mut heights: Vec<_> = shape.points.iter().map(|point| point[2]).collect();
            heights.sort_by(f32::total_cmp);
            // The bones bring it to its place.
            assert_eq!(heights, [30., 30., 110., 110.], "{form:?}");
        }
    }

    #[test]
    fn knows_the_place_on_the_texture() {
        for form in FORMS {
            let shapes = clothes(&nif(&[Plate { form, ..COAT }]), &[]).unwrap();
            let shape = &shapes[0];
            assert_eq!(shape.texture, "textures\\clothes\\coat.dds", "{form:?}");
            assert_eq!(shape.points.len(), shape.on_texture.len(), "{form:?}");
            for (point, place) in shape.points.iter().zip(&shape.on_texture) {
                let side = if point[0] < 0. { 0. } else { 1. };
                let height = if point[2] < 50. { 1. } else { 0. };
                assert_eq!(*place, [side, height], "{form:?}");
            }
            assert_eq!(shape.hole, None);
            let lace = Plate {
                form,
                hole: Some(90),
                ..COAT
            };
            let shapes = clothes(&nif(&[lace]), &[]).unwrap();
            assert_eq!(shapes[0].hole, Some(90), "{form:?}");
        }
        // Two bytes for a number: a half, below zero, and nearly nothing.
        for (bytes, number) in [
            ([0, 0x38], 0.5),
            ([0, 0xC1], -2.5),
            ([1, 0], 2_f32.powi(-24)),
        ] {
            assert_eq!(half(bytes), number);
        }
    }

    #[test]
    fn a_plugin_can_give_other_textures() {
        let hood = Plate {
            name: "Hood",
            ..COAT
        };
        let mesh = nif(&[COAT, hood]);
        let of = |part: &str, file: &str| {
            let shapes = clothes(&mesh, &[(part.into(), file.into())]).unwrap();
            let textures = shapes.into_iter().map(|shape| shape.texture);
            textures.collect::<Vec<_>>()
        };
        let own = "textures\\clothes\\coat.dds";
        assert_eq!(
            of("hood", "Clothes/Red.dds"),
            [own, "textures\\clothes\\red.dds"]
        );
        assert_eq!(of("cape", "Clothes/Red.dds"), [own, own]);
        // Also with the folder, or the one of somebody's computer.
        for file in [
            "\\textures\\a.dds",
            "C:\\Mods\\Data\\Textures\\a.dds",
            "a.dds",
        ] {
            assert_eq!(of("coat", file), ["textures\\a.dds", own], "{file}");
        }
        // And with skin on it, it is a body.
        let skin = "Actors\\Character\\Female\\FemaleBody_1.dds";
        assert_eq!(of("coat", skin), [own]);
        let bare = nif(&[Plate {
            textures: &[],
            ..COAT
        }]);
        assert_eq!(clothes(&bare, &[]).unwrap()[0].texture, "");
        let shapes = clothes(&bare, &[("coat".into(), "a.dds".into())]).unwrap();
        assert_eq!(shapes[0].texture, "textures\\a.dds");
    }

    #[test]
    fn a_texture_can_be_moved_and_made_smaller() {
        let mut file = nif(&[COAT]);
        let bytes = |place: [f32; 4]| place.map(f32::to_le_bytes).concat();
        // The last such place is that of the texture, those before are of the shape.
        let as_it_is = bytes([0., 0., 1., 1.]);
        let at = file.windows(16).rposition(|place| place == as_it_is);
        file[at.unwrap()..][..16].copy_from_slice(&bytes([0.5, 0.25, 2., 4.]));
        let shape = &clothes(&file, &[]).unwrap()[0];
        let expected = [[0.5, 4.25], [2.5, 4.25], [0.5, 0.25], [2.5, 0.25]];
        assert_eq!(shape.on_texture, expected);
    }

    #[test]
    fn a_body_is_left_out() {
        for form in FORMS {
            let coat = Plate { form, ..COAT };
            assert_eq!(left(coat), 1);
            for shader in 4..=6 {
                assert_eq!(left(Plate { shader, ..coat }), 0, "{form:?}");
            }
            assert_eq!(
                left(Plate {
                    flags: 1 << 21,
                    ..coat
                }),
                0,
                "{form:?}"
            );
            for name in ["3BA", "CBBE", "BaseShape_1", "Virtual Body", "HIMBO:0"] {
                assert_eq!(left(Plate { name, ..coat }), 0, "{name}");
            }
            for file in [
                "textures\\actors\\character\\female\\any.dds",
                "Textures/Somebody/FemaleBody_1.dds",
                "textures\\somebody\\torso_msn.dds",
                "textures\\somebody\\torso_sk.dds",
                "textures\\toys\\dildo.dds",
            ] {
                let textures = &["textures\\clothes\\a.dds", file];
                assert_eq!(left(Plate { textures, ..coat }), 0, "{file}");
            }
            let body = Plate {
                name: "Hands:1",
                textures: &["textures\\mod\\a.dds"],
                ..coat
            };
            assert_eq!(left(body), 0);
            assert_eq!(clothes(&nif(&[coat, body]), &[]).unwrap().len(), 1);
        }
    }

    /// To know how much of it the clothes cover.
    #[test]
    fn a_body_can_be_asked_for() {
        for form in FORMS {
            let coat = Plate { form, ..COAT };
            let skin = |plates: &[Plate]| {
                let shapes = with_skin(&nif(plates), &[]).unwrap();
                shapes.iter().map(|shape| shape.skin).collect::<Vec<_>>()
            };
            let of = |textures| Plate { textures, ..coat };
            let body = of(&["textures\\actors\\character\\female\\any.dds"]);
            assert_eq!(skin(&[coat, body]), [false, true], "{form:?}");
            assert_eq!(clothes(&nif(&[coat, body]), &[]).unwrap().len(), 1);
            for shader in [4, 5] {
                assert_eq!(skin(&[Plate { shader, ..coat }]), [true]);
            }
            let flags = 1 << 21;
            assert_eq!(skin(&[Plate { flags, ..coat }]), [true]);
            for name in ["3BA", "Hands:1"] {
                let textures = &["textures\\mod\\a.dds"];
                assert_eq!(
                    skin(&[Plate {
                        name,
                        ..of(textures)
                    }]),
                    [true]
                );
            }
            // Hair, what is below clothes, and what nobody sees are neither.
            let none = [
                Plate { shader: 6, ..coat },
                Plate {
                    name: "Panty",
                    ..coat
                },
                of(&["textures\\clothes\\lingerie\\silk.dds"]),
                Plate {
                    name: "Virtual Body",
                    ..coat
                },
                Plate { solid: 0., ..coat },
            ];
            for plate in none {
                assert_eq!(skin(&[coat, plate]), [false], "{plate:?}");
            }
        }
    }

    #[test]
    fn armour_that_is_called_like_a_body_stays() {
        let textures = &["textures\\clothes\\smith\\blacksmithfemalebody.dds"];
        for name in ["Wolf_Body", "UpperBody", "FemaleUnderwearBody:0"] {
            assert_eq!(
                left(Plate {
                    name,
                    textures,
                    ..COAT
                }),
                1,
                "{name}"
            );
        }
    }

    #[test]
    fn only_the_underwear_of_the_body_is_left_out() {
        let below = Plate {
            name: "Panty",
            ..COAT
        };
        let lace = Plate {
            textures: &["textures\\clothes\\lingerie\\silk.dds"],
            ..COAT
        };
        let textures = &["textures\\actors\\character\\female\\FemaleUnderwear.dds"];
        let layer = Plate { textures, ..below };
        let shapes = |plates: &[Plate]| clothes(&nif(plates), &[]).unwrap().len();
        assert_eq!(shapes(&[COAT, layer]), 1);
        assert_eq!(shapes(&[layer]), 0);
        assert_eq!(shapes(&[COAT, layer, below]), 2);
        assert_eq!(shapes(&[below, lace]), 2);
        // What is no clothing at all is never there.
        for name in ["Nipple Rings", "Vagina", "Piercings"] {
            assert_eq!(shapes(&[COAT, Plate { name, ..COAT }]), 1, "{name}");
        }
        let textures = &["textures\\toys\\dildo.dds"];
        assert_eq!(shapes(&[Plate { textures, ..COAT }]), 0);
    }

    /// Only something skimpy leaves out what is named like a body, see `Worn::bare`.
    #[test]
    fn a_small_part_is_no_body_whatever_its_name() {
        let named = |name, z| {
            let textures = &["textures\\armor\\studded\\body.dds"];
            let plate = Plate {
                name,
                textures,
                z,
                ..COAT
            };
            let all = clothes(&nif(&[plate]), &[]).unwrap();
            all.iter().map(|one| one.named_as_body).collect::<Vec<_>>()
        };
        assert_eq!(named("Body.011", [65., 79.]), [false]);
        for z in [[5., 110.], [45., 112.]] {
            assert_eq!(named("Body.011", z), [true]);
        }
        // Hands and feet are always small.
        assert_eq!(named("Body Hands", [65., 79.]), [true]);
        assert_eq!(named("Feet", [0., 7.]), [true]);
        // Made on a body, with the texture of armour. Without that one it is the body.
        assert_eq!(named("UUNP.00_Outfit.003", [80., 120.]), [false]);
        assert_eq!(named("UUNP Outfit", [5., 110.]), [true]);
        let plate = Plate {
            name: "UUNP Outfit",
            textures: &["textures\\mod\\a.dds"],
            ..COAT
        };
        assert_eq!(left(plate), 0);
    }

    #[test]
    fn what_nobody_sees_is_left_out() {
        assert_eq!(left(Plate { solid: 0., ..COAT }), 0);
        assert!(clothes(&hung(&[COAT], true), &[]).unwrap().is_empty());
    }

    #[test]
    fn points_without_a_place_are_none() {
        for (size, flags) in [(0, 0x10), (2, 0x10), (3, 0x80)] {
            let about = [size, 0, 0, 0, 0, flags, 0, 0];
            assert!(Shape::default().points(&about, &[1; 48]).is_none());
        }
    }

    /// Whatever is wrong with a file, there is an answer, and a triangle has all its corners.
    #[test]
    fn a_damaged_file_does_no_harm() {
        let whole = |shapes: Option<Vec<Shape>>| {
            for shape in shapes.into_iter().flatten() {
                let corners = shape.triangles.iter().flatten();
                assert!(
                    corners
                        .into_iter()
                        .all(|at| usize::from(*at) < shape.points.len())
                );
                let numbers = shape.points.iter().flatten();
                assert!(numbers.into_iter().all(|number| number.is_finite()));
            }
        };
        for form in FORMS {
            let file = nif(&[Plate { form, ..COAT }]);
            for end in 0..file.len() {
                assert!(clothes(&file[..end], &[]).is_none(), "{form:?} {end}");
            }
            for at in 0..file.len() {
                for value in [0, 1, 0x7F, 0xFF] {
                    let mut file = file.clone();
                    file[at] = value;
                    whole(clothes(&file, &[]));
                    // Also a number of four bytes.
                    let end = (at + 4).min(file.len());
                    file[at..end].fill(value);
                    whole(clothes(&file, &[]));
                }
            }
        }
    }
}
