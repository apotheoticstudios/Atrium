//! Meshes with names and numbers, mostly without points, and archives.
pub const SPINE: &str = "NPC Spine [Spn0]";
pub const PHYSICS: &str = "L Breast01";

/// A mesh of one shape. `points` stands for the size of the body.
pub struct Mesh<'a> {
    pub version: u32,
    pub shape: &'a str,
    pub bones: &'a [&'a str],
    pub points: u32,
    pub texture: &'a str,
    pub morphs: &'a str,
    /// Its points and triangles, as `cube` makes them.
    pub surface: &'a [u8],
}

pub const BODY: Mesh = Mesh {
    version: 100,
    shape: "3BA",
    bones: &[SPINE, PHYSICS],
    points: 40,
    texture: "textures\\actors\\character\\female\\femalebody_1.dds",
    morphs: "actors\\character\\character assets\\femalebody.tri",
    surface: &[],
};

pub fn numbers(numbers: &[u32]) -> Vec<u8> {
    numbers.iter().flat_map(|n| n.to_le_bytes()).collect()
}

fn long_text(text: &str) -> Vec<u8> {
    [&numbers(&[text.len() as u32]), text.as_bytes()].concat()
}

impl Mesh<'_> {
    pub fn bytes(&self) -> Vec<u8> {
        let mut texts = vec!["Scene Root", self.shape, "BODYTRI", self.morphs];
        texts.extend(self.bones);
        let count = self.bones.len() as u32;
        let mut skin = vec![0, 0, 0, count];
        skin.extend(1..=count);
        let mut blocks = vec![(0u16, numbers(&[0]))];
        blocks.extend((0..count).map(|bone| (0, numbers(&[4 + bone]))));
        blocks.push((1, numbers(&[1, 0])));
        blocks.push((2, numbers(&skin)));
        let points = match self.surface {
            [] => numbers(&[1, self.points * 8, 8]),
            surface => surface.to_vec(),
        };
        blocks.push((3, points));
        blocks.push((
            4,
            [numbers(&[2]), long_text(self.texture), long_text("")].concat(),
        ));
        if !self.morphs.is_empty() {
            blocks.push((5, numbers(&[2, 3])));
        }
        let kinds = [
            "NiNode",
            "BSTriShape",
            "BSDismemberSkinInstance",
            "NiSkinPartition",
            "BSShaderTextureSet",
            "NiStringExtraData",
        ];
        let mut file = b"Gamebryo File Format, Version 20.2.0.7\n".to_vec();
        file.extend([7, 0, 2, 20, 1, 12, 0, 0, 0]);
        file.extend(numbers(&[blocks.len() as u32, self.version]));
        file.extend([1, 0, 1, 0, 1, 0]);
        file.extend((kinds.len() as u16).to_le_bytes());
        kinds.iter().for_each(|kind| file.extend(long_text(kind)));
        let kind_of = blocks.iter().flat_map(|(kind, _)| kind.to_le_bytes());
        file.extend(kind_of);
        let sizes: Vec<_> = blocks.iter().map(|(_, b)| b.len() as u32).collect();
        file.extend(numbers(&sizes));
        file.extend(numbers(&[texts.len() as u32, 99]));
        texts.iter().for_each(|text| file.extend(long_text(text)));
        file.extend(numbers(&[0]));
        blocks.iter().for_each(|(_, block)| file.extend(block));
        file
    }
}

/// An archive with these files, each in a folder of its own.
pub fn archive(flags: u32, files: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let split = |file: &str| {
        file.rsplit_once('\\')
            .map(|(a, b)| (a.to_owned(), b.to_owned()))
    };
    let split: Vec<_> = files.iter().map(|(file, _)| split(file).unwrap()).collect();
    let folders: usize = split.iter().map(|(folder, _)| folder.len() + 1).sum();
    let names: usize = split.iter().map(|(_, name)| name.len() + 1).sum();
    let count = files.len() as u32;
    let mut file = b"BSA\0".to_vec();
    file.extend(numbers(&[105, 36, flags, count, count, folders as u32]));
    file.extend(numbers(&[names as u32, 0]));
    files
        .iter()
        .for_each(|_| file.extend(numbers(&[0, 0, 1, 0, 0, 0])));
    let mut at = file.len() + folders + files.len() * 17 + names;
    for ((folder, _), (_, content)) in split.iter().zip(files) {
        file.push(folder.len() as u8 + 1);
        file.extend(folder.bytes().chain([0]).chain([0; 8]));
        file.extend(numbers(&[content.len() as u32, at as u32]));
        at += content.len();
    }
    split
        .iter()
        .for_each(|(_, name)| file.extend(name.bytes().chain([0])));
    files.iter().for_each(|(_, content)| file.extend(content));
    file
}
