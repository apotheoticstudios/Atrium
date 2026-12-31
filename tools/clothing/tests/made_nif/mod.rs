//! Writes small meshes for tests: each shape is a flat plate that stands in front of us. And small
//! textures for them.
#![allow(dead_code)]
use flate2::Crc;
use flate2::read::ZlibDecoder;
use std::io::Read;

/// How the file says it. All of them are the same plate.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Form {
    Plain,
    /// With bones, which move it to its place.
    Bones,
    /// Of the older Skyrim.
    Old,
    OldBones,
    OldStrips,
}

#[derive(Clone, Copy, Debug)]
pub struct Plate<'a> {
    pub name: &'a str,
    pub form: Form,
    /// 0 is for most things, 5 for skin.
    pub shader: u32,
    pub flags: u32,
    pub solid: f32,
    /// They lie on it from the upper left corner to the lower right one.
    pub textures: &'a [&'a str],
    /// What is not more solid than this has a hole.
    pub hole: Option<u8>,
    /// From left to right for the one who wears it (the other way round for us), and from below.
    pub x: [f32; 2],
    pub z: [f32; 2],
}

pub const COAT: Plate = Plate {
    name: "Coat",
    form: Form::Plain,
    shader: 0,
    flags: 0,
    solid: 1.,
    textures: &["textures\\clothes\\coat.dds"],
    hole: None,
    x: [-20., 20.],
    z: [30., 110.],
};

fn ints(all: &[u32]) -> Vec<u8> {
    all.iter().flat_map(|n| n.to_le_bytes()).collect()
}

fn shorts(all: &[u16]) -> Vec<u8> {
    all.iter().flat_map(|n| n.to_le_bytes()).collect()
}

fn floats(all: &[f32]) -> Vec<u8> {
    all.iter().flat_map(|n| n.to_le_bytes()).collect()
}

fn counted(text: &str) -> Vec<u8> {
    [&(text.len() as u32).to_le_bytes(), text.as_bytes()].concat()
}

const NOTHING: u32 = u32::MAX;
const STRAIGHT: [f32; 9] = [1., 0., 0., 0., 1., 0., 0., 0., 1.];
/// How far the bone is away from where the points are.
const BONE: f32 = 50.;

fn object(name: u32, hidden: bool, to: [f32; 3]) -> Vec<u8> {
    let head = ints(&[name, 0, NOTHING, u32::from(hidden)]);
    [
        head,
        floats(&to),
        floats(&STRAIGHT),
        floats(&[1.]),
        ints(&[NOTHING]),
    ]
    .concat()
}

struct File {
    stream: u32,
    names: Vec<String>,
    blocks: Vec<(&'static str, Vec<u8>)>,
}

impl File {
    fn name(&mut self, name: &str) -> u32 {
        self.names.push(name.into());
        self.names.len() as u32 - 1
    }

    fn bytes(&self) -> Vec<u8> {
        let mut kinds: Vec<_> = self.blocks.iter().map(|(kind, _)| *kind).collect();
        kinds.sort_unstable();
        kinds.dedup();
        let count = self.blocks.len() as u32;
        let mut file = b"Gamebryo File Format, Version 20.2.0.7\n".to_vec();
        file.extend(
            [
                &ints(&[0x1402_0007])[..],
                &[1],
                &ints(&[12, count, self.stream]),
            ]
            .concat(),
        );
        file.extend([1, 0, 1, 0, 1, 0]);
        file.extend(shorts(&[kinds.len() as u16]));
        kinds.iter().for_each(|kind| file.extend(counted(kind)));
        for (kind, _) in &self.blocks {
            file.extend(shorts(&[kinds.binary_search(kind).unwrap() as u16]));
        }
        for (_, data) in &self.blocks {
            file.extend(ints(&[data.len() as u32]));
        }
        file.extend(ints(&[self.names.len() as u32, 100]));
        self.names
            .iter()
            .for_each(|name| file.extend(counted(name)));
        file.extend(ints(&[0]));
        self.blocks.iter().for_each(|(_, data)| file.extend(data));
        file
    }

    fn plate(&mut self, plate: &Plate) {
        let at = self.blocks.len() as u32;
        let name = self.name(plate.name);
        let has_bones = [Form::Bones, Form::OldBones].contains(&plate.form);
        // The bone brings the points up again.
        let down = if has_bones { BONE } else { 0. };
        let ([left, right], [low, high]) = (plate.x, plate.z.map(|z| z - down));
        let points = [
            [left, 5., low],
            [right, 5., low],
            [left, 5., high],
            [right, 5., high],
        ];
        let triangles = [0, 1, 2, 1, 3, 2];
        let (shader, textures, skin) = (at + 1, at + 2, at + 3);
        let own_skin = if has_bones { skin } else { NOTHING };
        let on_texture = [[0., 1.], [1., 1.], [0., 0.], [1., 0.]];
        let holes = at + 3 + 3 * u32::from(has_bones);
        let holes = holes + u32::from(![Form::Plain, Form::Bones].contains(&plate.form));
        let holes = plate.hole.map_or(NOTHING, |_| holes);
        // Twelve bytes for the place, four for the one on the texture, and four for the direction.
        let about = [0x05, 0x03, 0x04, 0, 0, 0x10 | 0x20 | 0x80, 0, 0];
        let packed = |(point, on_texture): (&[f32; 3], &[f32; 2])| {
            // A one as a number of two bytes.
            let on_texture = on_texture.map(|part| if part == 1. { 0x3C00 } else { 0 });
            [floats(point), shorts(&on_texture), vec![128, 255, 128, 0]].concat()
        };
        let packed = points.iter().zip(&on_texture).flat_map(packed);
        let packed = packed.collect::<Vec<u8>>();
        let mut shape = object(name, false, [0.; 3]);
        let mut old = None;
        let kind = match plate.form {
            Form::Plain | Form::Bones => {
                let own = if has_bones { 0 } else { packed.len() as u32 };
                shape.extend(floats(&[0.; 4]));
                shape.extend(ints(&[own_skin, shader, holes]));
                shape.extend(about);
                shape.extend([shorts(&[2, 4]), ints(&[own])].concat());
                if !has_bones {
                    shape.extend([packed.clone(), shorts(&triangles)].concat());
                }
                shape.extend(ints(&[0]));
                "BSTriShape"
            }
            _ => {
                let is_strip = plate.form == Form::OldStrips;
                let data = if has_bones { at + 6 } else { at + 3 };
                shape.extend(ints(&[data, own_skin, 0, NOTHING]));
                shape.push(0);
                shape.extend(ints(&[shader, holes]));
                let mut data = [ints(&[0]), shorts(&[4]), vec![0, 0, 1]].concat();
                data.extend(floats(&points.concat()));
                data.extend([shorts(&[0x1001]), ints(&[0]), vec![1]].concat());
                data.extend(floats(&[[0., 1., 0.]; 4].concat()));
                // Two more directions for each point, the ball around it, and colours.
                data.extend([vec![0; 4 * 24 + 16], vec![1], vec![0; 4 * 16]].concat());
                data.extend(floats(&on_texture.concat()));
                data.extend([shorts(&[0]), ints(&[NOTHING]), shorts(&[2])].concat());
                if is_strip {
                    data.extend([shorts(&[1, 4]), vec![1], shorts(&[0, 1, 2, 3])].concat());
                } else {
                    data.extend([ints(&[6]), vec![1], shorts(&triangles), shorts(&[0])].concat());
                }
                old = Some(if is_strip {
                    ("NiTriStripsData", data)
                } else {
                    ("NiTriShapeData", data)
                });
                if is_strip {
                    "NiTriStrips"
                } else {
                    "NiTriShape"
                }
            }
        };
        let mut look = ints(&[plate.shader, NOTHING, 0, NOTHING, plate.flags, 0]);
        look.extend([floats(&[0., 0., 1., 1.]), ints(&[textures])].concat());
        look.extend(
            [
                floats(&[0., 0., 0., 1.]),
                ints(&[3]),
                floats(&[plate.solid]),
            ]
            .concat(),
        );
        look.extend([0; 40]);
        let mut set = ints(&[plate.textures.len() as u32]);
        plate
            .textures
            .iter()
            .for_each(|file| set.extend(counted(file)));
        self.blocks.extend([
            (kind, shape),
            ("BSLightingShaderProperty", look),
            ("BSShaderTextureSet", set),
        ]);
        if has_bones {
            // The bone is the second block of the file.
            self.blocks.push((
                "BSDismemberSkinInstance",
                ints(&[skin + 1, skin + 2, 0, 1, 1, 0]),
            ));
            let move_to = |z: f32| floats(&[&STRAIGHT[..], &[0., 0., z, 1.]].concat());
            let mut data = [move_to(0.), ints(&[1]), vec![1], move_to(-10.)].concat();
            data.extend([floats(&[0.; 4]), shorts(&[1, 0]), floats(&[1.])].concat());
            self.blocks.push(("NiSkinData", data));
            let mut parts = ints(&[1]);
            if old.is_none() {
                parts.extend([ints(&[packed.len() as u32, 20]), about.to_vec(), packed].concat());
            }
            parts.extend(shorts(&[4, 2, 1, 0, 1, 0]));
            parts.extend([vec![1], shorts(&[0, 1, 2, 3]), vec![1], floats(&[1.; 4])].concat());
            // The lengths of the strips, of which there are none, and the triangles.
            parts.extend([vec![1], shorts(&triangles), vec![1], vec![0; 4]].concat());
            parts.extend([vec![0; 2], about.to_vec(), shorts(&triangles)].concat());
            self.blocks.push(("NiSkinPartition", parts));
        }
        self.blocks.extend(old);
        if let Some(hole) = plate.hole {
            // It tests whether something is more solid.
            let head = [ints(&[NOTHING, 0, NOTHING]), shorts(&[0x1200])].concat();
            let holes = [head, vec![hole]].concat();
            self.blocks.push(("NiAlphaProperty", holes));
        }
    }
}

/// The bytes of a `.nif`.
pub fn nif(plates: &[Plate]) -> Vec<u8> {
    hung(plates, false)
}

/// The same, where all of it is in a node that may be hidden.
pub fn hung(plates: &[Plate], hidden: bool) -> Vec<u8> {
    let is_old = |plate: &Plate| ![Form::Plain, Form::Bones].contains(&plate.form);
    let mut file = File {
        stream: if plates.iter().any(is_old) { 83 } else { 100 },
        names: Vec::new(),
        blocks: Vec::new(),
    };
    let (root, bone) = (file.name("Scene Root"), file.name("NPC Spine"));
    file.blocks.push(("BSFadeNode", Vec::new()));
    // `move_to` of the bone takes ten away again.
    let bone = [object(bone, false, [0., 0., BONE + 10.]), ints(&[0, 0])].concat();
    file.blocks.push(("NiNode", bone));
    let mut children = vec![1];
    for plate in plates {
        children.push(file.blocks.len() as u32);
        file.plate(plate);
    }
    let count = children.len() as u32;
    let node = [
        object(root, hidden, [0.; 3]),
        ints(&[count]),
        ints(&children),
        ints(&[0]),
    ];
    file.blocks[0].1 = node.concat();
    file.bytes()
}

/// The bytes of a `.dds` with this kind of blocks, or with `BGRA` for single pixels.
pub fn dds(kind: &[u8; 4], [wide, high]: [u32; 2], smaller: u32, data: &[u8]) -> Vec<u8> {
    let mut head = vec![0; 128];
    let mut set = |at: usize, value: u32| head[at..at + 4].copy_from_slice(&value.to_le_bytes());
    for (at, value) in [(4, 124), (12, high), (16, wide), (28, smaller), (76, 32)] {
        set(at, value);
    }
    if kind == b"BGRA" {
        let places = [0xFF_0000, 0xFF00, 0xFF, 0xFF00_0000];
        set(88, 32);
        [92, 96, 100, 104]
            .into_iter()
            .zip(places)
            .for_each(|(at, place)| set(at, place));
    } else {
        head[84..88].copy_from_slice(kind);
    }
    head[..4].copy_from_slice(b"DDS ");
    [&head, data].concat()
}

/// The rows of a picture of 256 by 256 with a note: red, green, blue and how solid it is.
pub fn pixels(png: &[u8]) -> Vec<Vec<[u8; 4]>> {
    let (kinds, rows) = parts(png);
    assert_eq!(kinds, ["IHDR", "tEXt", "IDAT", "IEND"]);
    assert_eq!((rows.len(), rows[0].len()), (256, 256));
    rows
}

/// What a picture of any size is made of, and its rows.
pub fn parts(png: &[u8]) -> (Vec<String>, Vec<Vec<[u8; 4]>>) {
    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    let (mut rest, mut packed, mut kinds) = (&png[8..], Vec::new(), Vec::new());
    let mut size_of_all = [0; 2];
    while !rest.is_empty() {
        let size = u32::from_be_bytes(rest[..4].try_into().unwrap()) as usize;
        let (kind, data) = (&rest[4..8], &rest[8..8 + size]);
        let mut sum = Crc::new();
        sum.update(&rest[4..8 + size]);
        assert_eq!(rest[8 + size..12 + size], sum.sum().to_be_bytes());
        match kind {
            b"IHDR" => {
                let side = |at: usize| u32::from_be_bytes(data[at..at + 4].try_into().unwrap());
                size_of_all = [side(0), side(4)].map(|side| side as usize);
                // With eight bits for each of the four.
                assert_eq!(data[8..], [8, 6, 0, 0, 0]);
            }
            b"IDAT" => packed.extend(data),
            _ => (),
        }
        kinds.push(String::from_utf8(kind.to_vec()).unwrap());
        rest = &rest[12 + size..];
    }
    let mut rows = Vec::new();
    ZlibDecoder::new(&packed[..])
        .read_to_end(&mut rows)
        .unwrap();
    let [wide, high] = size_of_all;
    let length = wide * 4 + 1;
    assert_eq!(rows.len(), high * length);
    let row = |row: &[u8]| {
        assert_eq!(row[0], 1);
        let mut now = [0_u8; 4];
        let pixels = row[1..].chunks(4).map(|more| {
            now = [0, 1, 2, 3].map(|i| now[i].wrapping_add(more[i]));
            now
        });
        pixels.collect()
    };
    (kinds, rows.chunks(length).map(row).collect())
}
