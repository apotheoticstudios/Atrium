//! A mesh for the Special Edition that can be changed and written again: its points can move, some of
//! them can be cut off, and it can name its file with morphs. The layout is the public description of
//! the NifTools project, nif.xml. What happens with the rest when points go is as in nifly, the
//! library of BodySlide (github.com/ousnius/nifly, GPL-3.0, read at 47993ec).
//!
//! `None` always means that this mesh has something that nobody tried here. BodySlide makes it then.
use crate::nif::Rest;
use std::collections::BTreeMap;

type Corners = [u16; 3];

#[derive(Clone)]
pub struct Nif {
    /// Before the number of blocks, and from there to their kinds.
    start: Vec<u8>,
    about: Vec<u8>,
    kinds: Vec<Vec<u8>>,
    names: Vec<Vec<u8>>,
    groups: Vec<u8>,
    /// The number of its kind, and what is in it.
    blocks: Vec<(u16, Vec<u8>)>,
    end: Vec<u8>,
}

/// One shape, with all that has to do with its points.
#[derive(Clone)]
pub struct Shape {
    pub name: Vec<u8>,
    /// What each point has, how many bytes that is, and all of them.
    pub about: u64,
    pub size: usize,
    pub points: Vec<u8>,
    parts: Vec<Part>,
    /// The blocks: its own, and those that say how it moves with the bones.
    pub at: usize,
    /// Where its own says how many points it has.
    counts: usize,
    skin: Option<[usize; 3]>,
    shader: usize,
}

/// Skyrim draws a shape in parts, each with its own bones. A shape without bones is one part.
#[derive(Clone, Default)]
struct Part {
    bones: Vec<u8>,
    /// For each of its points: the number in the shape, how much each bone moves it, and which.
    own: Vec<u16>,
    weights: Option<Vec<[u8; 16]>>,
    which: Option<Vec<[u8; 4]>>,
    /// Whether it has its triangles twice.
    twice: bool,
    triangles: Vec<Corners>,
    /// How far away it is seen, and what its points have.
    last: Vec<u8>,
}

/// What a point can have. A place on the texture is two numbers of 16 bits, and the others here are
/// three bytes, and one of the other way along the texture.
pub const PLACE: u32 = 0;
pub const TEXTURE: u32 = 1;
pub const NORMAL: u32 = 3;
pub const TANGENT: u32 = 4;
const BONES: u32 = 6;

/// What moves a point: which shape has the bone, its number there, and how much it does.
pub type Pull = Vec<(usize, usize, f32)>;

const PARTS: &[u8] = b"NiSkinPartition";
const LIMBS: &[u8] = b"BSDismemberSkinInstance";
const TEXT: &[u8] = b"NiStringExtraData";
const MORPHS: &[u8] = b"BODYTRI";
const LOCKED: &[u8] = b"LOCKEDNORM";
/// Nothing, as a number of a block or a name.
const NONE: usize = 0xffff_ffff;

/// A number with four bytes.
fn four(number: usize) -> [u8; 4] {
    (number as u32).to_le_bytes()
}

fn two(number: usize) -> [u8; 2] {
    (number as u16).to_le_bytes()
}

fn keep<T>(all: &mut Vec<T>, kept: &[bool]) {
    let mut kept = kept.iter();
    all.retain(|_| kept.next() == Some(&true));
}

fn triangles_in(bytes: &[u8]) -> Vec<Corners> {
    let all = bytes.as_chunks::<2>().0.as_chunks().0.iter();
    all.map(|corners| corners.map(u16::from_le_bytes)).collect()
}

fn bytes_of(triangles: &[Corners]) -> impl Iterator<Item = u8> {
    triangles.iter().flatten().flat_map(|at| at.to_le_bytes())
}

impl Nif {
    pub fn read(file: &[u8]) -> Option<Self> {
        let line = file.iter().position(|b| *b == b'\n')? + 1;
        let mut rest = Rest(file.get(line..)?);
        let (version, _, user) = (rest.number(4)?, rest.number(1)?, rest.number(4)?);
        let start = file[..line + 9].to_vec();
        let count = rest.number(4)?;
        let about = rest.0;
        // Skyrim Special Edition only.
        if (version, user, rest.number(4)?) != (0x1402_0007, 12, 100) {
            return None;
        }
        for _ in 0..3 {
            rest.text(1)?;
        }
        let about = about[..about.len() - rest.0.len()].to_vec();
        let kinds = (0..rest.number(2)?).map(|_| Some(rest.text(4)?.to_vec()));
        let kinds = kinds.collect::<Option<Vec<_>>>()?;
        let mut kind_of = Rest(rest.take(count.checked_mul(2)?)?);
        let mut sizes = Rest(rest.take(count.checked_mul(4)?)?);
        let (names, _longest) = (rest.number(4)?, rest.number(4)?);
        let names = (0..names).map(|_| Some(rest.text(4)?.to_vec()));
        let names = names.collect::<Option<Vec<_>>>()?;
        let mut groups = rest.0;
        let count_of = rest.number(4)?.checked_mul(4)?;
        rest.take(count_of)?;
        groups = &groups[..4 + count_of];
        let block = |_| {
            let kind = kind_of.number(2)?;
            // The highest bit is for something else.
            kinds.get(kind & 0x7fff)?;
            Some((kind as u16, rest.take(sizes.number(4)?)?.to_vec()))
        };
        let blocks = (0..count).map(block).collect::<Option<_>>()?;
        let groups = groups.to_vec();
        Some(Self {
            start,
            about,
            blocks,
            end: rest.0.to_vec(),
            kinds,
            names,
            groups,
        })
    }

    pub fn write(&self) -> Vec<u8> {
        let mut file = self.start.clone();
        file.extend(four(self.blocks.len()));
        file.extend(&self.about);
        file.extend(two(self.kinds.len()));
        let text = |file: &mut Vec<u8>, text: &[u8]| {
            file.extend(four(text.len()));
            file.extend(text);
        };
        self.kinds.iter().for_each(|kind| text(&mut file, kind));
        file.extend(self.blocks.iter().flat_map(|(kind, _)| kind.to_le_bytes()));
        file.extend(self.blocks.iter().flat_map(|(_, own)| four(own.len())));
        file.extend(four(self.names.len()));
        let longest = self.names.iter().map(Vec::len).max();
        file.extend(four(longest.unwrap_or(0)));
        self.names.iter().for_each(|name| text(&mut file, name));
        file.extend(&self.groups);
        self.blocks.iter().for_each(|(_, own)| file.extend(own));
        file.extend(&self.end);
        file
    }

    fn kind(&self, at: usize) -> &[u8] {
        let own = self.blocks.get(at);
        own.map_or(&[], |(kind, _)| &self.kinds[usize::from(kind & 0x7fff)])
    }

    fn block(&self, at: usize) -> Option<Rest<'_>> {
        Some(Rest(&self.blocks.get(at)?.1))
    }

    fn has_name(&self, name: &[u8]) -> bool {
        self.names.iter().any(|own| own == name)
    }

    fn number_of(&mut self, name: &[u8]) -> usize {
        let known = self.names.iter().position(|own| own == name);
        known.unwrap_or_else(|| {
            self.names.push(name.to_vec());
            self.names.len() - 1
        })
    }

    /// All shapes, in the order of the file.
    pub fn shapes(&self) -> Option<Vec<Shape>> {
        // Points whose light stays as it is.
        if self.has_name(LOCKED) {
            return None;
        }
        let mut all = Vec::new();
        for at in 0..self.blocks.len() {
            match self.kind(at) {
                b"BSTriShape" => all.push(self.shape(at)?),
                kind if kind.ends_with(b"TriShape") || kind == b"NiTriStrips" => return None,
                _ => (),
            }
        }
        // Two shapes that share how they move, so that a change of one is one of the other.
        let mut skins: Vec<_> = all.iter().filter_map(|shape| shape.skin).collect();
        skins.as_flattened_mut().sort_unstable();
        let mut pairs = skins.as_flattened().windows(2);
        (!pairs.any(|pair| pair[0] == pair[1])).then_some(all)
    }

    fn shape(&self, at: usize) -> Option<Shape> {
        let mut rest = self.block(at)?;
        let whole = rest.0.len();
        let name = self.names.get(rest.number(4)?).cloned();
        let more = rest.number(4)?;
        // What is linked to it, where it is, and how far it goes.
        rest.take(more.checked_mul(4)?.checked_add(4 + 4 + 52 + 4 + 16)?)?;
        let (skin, shader) = (rest.number(4)?, rest.number(4)?);
        rest.take(4)?;
        let about = u64::from_le_bytes(rest.take(8)?.try_into().ok()?);
        let counts = whole - rest.0.len();
        let (corners, count) = (rest.number(2)? * 6, rest.number(2)?);
        let length = rest.number(4)?;
        let mut shape = Shape {
            name: name.unwrap_or_default(),
            about,
            size: (about & 0xF) as usize * 4,
            points: Vec::new(),
            parts: Vec::new(),
            at,
            counts,
            skin: None,
            shader,
        };
        if skin == NONE {
            shape.points = rest.take(count * shape.size)?.to_vec();
            let triangles = triangles_in(rest.take(corners)?);
            shape.parts = vec![Part {
                triangles,
                ..Part::default()
            }];
            if length != count * shape.size + corners {
                return None;
            }
        } else {
            let kind = self.kind(skin);
            // One with bones has them in another block, and nothing here.
            if length != 0 || !matches!(kind, b"NiSkinInstance" | LIMBS) {
                return None;
            }
            let mut own = self.block(skin)?;
            let (bones, parts) = (own.number(4)?, own.number(4)?);
            shape.skin = Some([skin, bones, parts]);
            if self.kind(parts) != PARTS {
                return None;
            }
            self.parts(parts, &mut shape)?;
        }
        // For particles.
        if rest.number(4)? != 0 || !rest.0.is_empty() {
            return None;
        }
        let count = shape.count();
        let mut corners = shape.parts.iter().flat_map(|part| &part.triangles);
        let is_whole = corners.all(|corners| corners.iter().all(|at| usize::from(*at) < count));
        let fits = |what| !shape.has(what) || shape.place_of(what) + 4 <= shape.size;
        let fits = [TEXTURE, NORMAL, TANGENT].into_iter().all(fits);
        // Its place, and a number that belongs to its light, come first in each point.
        (is_whole && fits && shape.size >= 16 && shape.has(PLACE)).then_some(shape)
    }

    fn parts(&self, at: usize, shape: &mut Shape) -> Option<()> {
        let mut rest = self.block(at)?;
        let count = rest.number(4)?;
        let (length, size) = (rest.number(4)?, rest.number(4)?);
        let about = rest.take(8)?;
        if size != shape.size || about != shape.about.to_le_bytes() || length % size.max(1) != 0 {
            return None;
        }
        shape.points = rest.take(length)?.to_vec();
        for _ in 0..count {
            let mut next = || rest.number(2);
            let [points, corners] = [next()?, next()?];
            let [bones, strips, weights] = [next()?, next()?, next()?];
            let mut part = Part {
                bones: rest.take(bones * 2)?.to_vec(),
                ..Part::default()
            };
            // Whether it has the numbers of its points.
            if strips != 0 || weights != 4 || rest.number(1)? != 1 {
                return None;
            }
            let own = rest.take(points * 2)?.as_chunks().0.iter();
            part.own = own.map(|at| u16::from_le_bytes(*at)).collect();
            if rest.number(1)? != 0 {
                part.weights = Some(rest.take(points * 16)?.as_chunks().0.to_vec());
            }
            part.twice = rest.number(1)? != 0;
            let first = part.twice.then(|| rest.take(corners * 6)).flatten();
            if rest.number(1)? != 0 {
                part.which = Some(rest.take(points * 4)?.as_chunks().0.to_vec());
            }
            part.last = rest.take(2 + 8)?.to_vec();
            let triangles = rest.take(corners * 6)?;
            if first.is_some_and(|first| first != triangles) {
                return None;
            }
            part.triangles = triangles_in(triangles);
            shape.parts.push(part);
        }
        rest.0.is_empty().then_some(())
    }

    /// Whether the light of a shape is in a texture for the whole body.
    pub fn is_in_texture(&self, shape: &Shape) -> Option<bool> {
        let kind = self.kind(shape.shader);
        if shape.shader == NONE {
            return Some(false);
        }
        let mut rest = self.block(shape.shader)?;
        match kind {
            b"BSLightingShaderProperty" => rest.take(4)?,
            b"BSEffectShaderProperty" => &[],
            _ => return None,
        };
        rest.take(4)?;
        let more = rest.number(4)?;
        rest.take(more.checked_mul(4)?.checked_add(4)?)?;
        Some(rest.number(4)? & 1 << 12 != 0)
    }

    /// Puts a changed shape into the file. Its points can be fewer than before.
    pub fn put(&mut self, shape: &Shape) {
        let own = &mut self.blocks[shape.at].1;
        own.truncate(shape.counts);
        let Some([_, _, parts]) = shape.skin else {
            let triangles = &shape.parts[0].triangles;
            own.extend([two(triangles.len()), two(shape.count())].concat());
            own.extend(four(shape.points.len() + triangles.len() * 6));
            own.extend(&shape.points);
            own.extend(bytes_of(triangles));
            own.extend(four(0));
            return;
        };
        own.extend([0; 2 + 2 + 4 + 4]);
        let mut all = Vec::with_capacity(shape.points.len() * 2);
        all.extend(four(shape.parts.len()));
        all.extend([four(shape.points.len()), four(shape.size)].concat());
        all.extend(shape.about.to_le_bytes());
        all.extend(&shape.points);
        for part in &shape.parts {
            let sizes = [part.own.len(), part.triangles.len(), part.bones.len() / 2];
            all.extend(sizes.into_iter().flat_map(two));
            all.extend([two(0), two(4)].concat());
            all.extend(&part.bones);
            all.push(1);
            all.extend(part.own.iter().flat_map(|at| at.to_le_bytes()));
            all.push(part.weights.is_some().into());
            all.extend(part.weights.iter().flatten().flatten());
            all.push(part.twice.into());
            if part.twice {
                all.extend(bytes_of(&part.triangles));
            }
            all.push(part.which.is_some().into());
            all.extend(part.which.iter().flatten().flatten());
            all.extend(&part.last);
            all.extend(bytes_of(&part.triangles));
        }
        self.blocks[parts].1 = all;
    }

    /// Cuts these points off, and all triangles with one of them. If nothing is left, the shape has no
    /// points after this, and `remove` has to take it out.
    pub fn cut(&mut self, shape: &mut Shape, gone: &[bool]) -> Option<()> {
        if !gone.contains(&true) {
            return Some(());
        }
        let mut left = 0;
        let place = |gone: &bool| {
            left += u16::from(!gone);
            (!gone).then(|| left - 1)
        };
        let places: Vec<Option<u16>> = gone.iter().map(place).collect();
        let place = |at: u16| places.get(usize::from(at)).copied().flatten();
        let points = shape.points.chunks_exact(shape.size).zip(&places);
        let points = points.filter(|(_, place)| place.is_some());
        shape.points = points.flat_map(|(own, _)| own).copied().collect();
        for part in &mut shape.parts {
            let kept: Vec<_> = part.own.iter().map(|at| place(*at).is_some()).collect();
            part.weights.iter_mut().for_each(|all| keep(all, &kept));
            part.which.iter_mut().for_each(|all| keep(all, &kept));
            part.own = part.own.iter().filter_map(|at| place(*at)).collect();
            let new = |[a, b, c]: &Corners| Some([place(*a)?, place(*b)?, place(*c)?]);
            part.triangles = part.triangles.iter().filter_map(new).collect();
        }
        if shape.parts.iter().all(|part| part.triangles.is_empty()) {
            shape.points.clear();
            return Some(());
        }
        if let Some([skin, bones, _]) = shape.skin {
            let empty = |part: &Part| part.triangles.is_empty();
            let empty: Vec<_> = shape.parts.iter().map(empty).collect();
            if empty.contains(&true) {
                self.remove_parts(shape, skin, &empty)?;
            }
            self.cut_bones(bones, place)?;
        }
        self.put(shape);
        Some(())
    }

    /// Takes the parts without triangles away, here and in the list of what they cover.
    fn remove_parts(&mut self, shape: &mut Shape, skin: usize, empty: &[bool]) -> Option<()> {
        let mut is_empty = empty.iter();
        shape.parts.retain(|_| is_empty.next() == Some(&false));
        if self.kind(skin) != LIMBS {
            return Some(());
        }
        let own = &mut self.blocks[skin].1;
        let mut rest = Rest(own);
        rest.take(12)?;
        let bones = rest.number(4)?;
        rest.take(bones.checked_mul(4)?)?;
        let start = own.len() - rest.0.len();
        if rest.number(4)? != empty.len() || rest.0.len() != empty.len() * 4 {
            return None;
        }
        let limbs = rest.0.as_chunks::<4>().0.iter().zip(empty);
        let limbs: Vec<_> = limbs
            .filter(|(_, gone)| !**gone)
            .map(|(own, _)| *own)
            .collect();
        own.truncate(start);
        own.extend(four(limbs.len()));
        for (at, [_, _, a, b]) in limbs.into_iter().enumerate() {
            own.extend([1, shape.is_first(at).into(), a, b]);
        }
        Some(())
    }

    /// The list of the points that each bone moves.
    fn cut_bones(&mut self, at: usize, place: impl Fn(u16) -> Option<u16>) -> Option<()> {
        if self.kind(at) != b"NiSkinData" {
            return None;
        }
        let mut rest = self.block(at)?;
        let mut all = rest.0.get(..52 + 4 + 1)?.to_vec();
        rest.take(52)?;
        let bones = rest.number(4)?;
        if rest.number(1)? != 0 {
            for _ in 0..bones {
                all.extend(rest.take(52 + 16)?);
                let count = rest.number(2)?;
                let own = rest.take(count * 6)?.as_chunks::<6>().0.iter();
                let own = own.filter_map(|[a, b, weight @ ..]| {
                    let [a, b] = place(u16::from_le_bytes([*a, *b]))?.to_le_bytes();
                    let [c, d, e, f] = *weight;
                    Some([a, b, c, d, e, f])
                });
                let own: Vec<_> = own.collect();
                all.extend(two(own.len()));
                all.extend(own.as_flattened());
            }
            self.blocks[at].1 = all;
        }
        Some(())
    }

    /// Where a block names others by their numbers. `None` for a kind that this does not know.
    fn links(&self, at: usize) -> Option<Vec<usize>> {
        let own = &self.blocks.get(at)?.1;
        let (mut rest, mut all) = (Rest(own), Vec::new());
        let mut link = |rest: &mut Rest, count: usize| {
            let start = own.len() - rest.0.len();
            rest.take(count.checked_mul(4)?)?;
            all.extend((0..count).map(|at| start + at * 4));
            Some(())
        };
        // Its name, what is linked to it, and what moves it.
        let mut object = |rest: &mut Rest| {
            rest.take(4)?;
            let more = rest.number(4)?;
            link(rest, more.checked_add(1)?)
        };
        match self.kind(at) {
            b"NiNode" | b"BSFadeNode" | b"BSLeafAnimNode" | b"NiBillboardNode" | b"BSTriShape" => {
                object(&mut rest)?;
                rest.take(4 + 52)?;
                link(&mut rest, 1)?;
                if self.kind(at) == b"BSTriShape" {
                    rest.take(16)?;
                    link(&mut rest, 3)?;
                } else {
                    for _ in 0..2 {
                        let count = rest.number(4)?;
                        link(&mut rest, count)?;
                    }
                }
            }
            b"NiSkinInstance" | LIMBS => {
                link(&mut rest, 3)?;
                let count = rest.number(4)?;
                link(&mut rest, count)?;
            }
            b"BSLightingShaderProperty" => {
                rest.take(4)?;
                object(&mut rest)?;
                rest.take(8 + 16)?;
                link(&mut rest, 1)?;
            }
            b"BSEffectShaderProperty" | b"NiAlphaProperty" => object(&mut rest)?,
            b"NiSkinData" | PARTS | b"BSShaderTextureSet" | b"BSXFlags" | b"BSInvMarker" => (),
            kind if kind.ends_with(b"ExtraData") => (),
            _ => return None,
        }
        Some(all)
    }

    /// Where a block has the numbers of names.
    fn names_in(&self, at: usize) -> &'static [usize] {
        match self.kind(at) {
            TEXT => &[0, 4],
            PARTS | b"NiSkinData" | b"NiSkinInstance" | LIMBS | b"BSShaderTextureSet" => &[],
            b"BSLightingShaderProperty" => &[4],
            _ => &[0],
        }
    }

    /// Puts a shape of another mesh in the place of the `old` ones, with the name of the first. Its
    /// points are where somebody wears them. They move with the bones of the old ones, so that no skin
    /// swings through its cloth: `pulls` says it for each of them, and `limbs` which part of the body
    /// it belongs to.
    pub fn swap(
        &mut self,
        old: &[Shape],
        (other, new): (&Self, &Shape),
        pulls: &[Pull],
        limbs: &[u16],
    ) -> Option<()> {
        let first = old.first()?;
        let ([skin, data, parts], [theirs, ..]) = (first.skin?, new.skin?);
        let at = self.copy(other, new.at, &mut BTreeMap::from([(theirs, skin)]))?;
        let name = four(self.number_of(&first.name));
        let mut new = new.clone();
        (new.at, new.skin) = (at, Some([skin, data, parts]));
        let own = &mut self.blocks[at].1;
        own[..4].copy_from_slice(&name);
        own.get_mut(72..88)?.copy_from_slice(&around(&new));
        new.counts = own.len() - 12;
        let parent = (0..self.blocks.len()).find_map(|node| {
            let is_node = self.kind(node).ends_with(b"Node");
            let links = self.links(node).filter(|_| is_node)?;
            let own = &self.blocks[node].1;
            let is_it = |link: &usize| own[*link..].starts_with(&four(first.at));
            Some((node, links.into_iter().find(is_it)?))
        });
        let (parent, link) = parent?;
        self.blocks[parent].1[link..link + 4].copy_from_slice(&four(at));

        // All bones, each once, and the place of those of each old shape in this list.
        let (mut nodes, mut bones, mut places) = (Vec::new(), Vec::new(), Vec::new());
        for shape in old {
            let [skin, data, _] = shape.skin?;
            let (mut own, mut rest) = (self.block(skin)?, self.block(data)?);
            own.take(12)?;
            let count = own.number(4)?;
            let links = own.take(count.checked_mul(4)?)?.as_chunks::<4>().0;
            let start = Matrix::read(rest.take(52)?)?;
            if rest.number(4)? != count {
                return None;
            }
            let (is_full, mut all) = (rest.number(1)? != 0, Vec::new());
            for link in links {
                let own = Matrix::read(rest.take(52)?)?.after(&start);
                let bone = [&own.bytes(), rest.take(16)?].concat();
                let points = rest.number(2)?;
                rest.take(if is_full { points * 6 } else { 0 })?;
                let known = nodes.iter().position(|node| node == link);
                all.push(known.unwrap_or_else(|| {
                    nodes.push(*link);
                    bones.push(bone);
                    nodes.len() - 1
                }));
            }
            places.push(all);
        }
        let pulls = pulls.iter().map(|own| {
            let mut all = BTreeMap::new();
            for (shape, bone, much) in own {
                *all.entry(*places.get(*shape)?.get(*bone)?).or_insert(0.) += much;
            }
            // A point has room for four.
            let mut all: Vec<_> = all.into_iter().collect();
            all.sort_by(|a, b| b.1.total_cmp(&a.1));
            all.truncate(4);
            let sum: f32 = all.iter().map(|own| own.1).sum();
            all.iter_mut().for_each(|own| own.1 /= sum);
            (sum > 0.).then_some(all)
        });
        let pulls: Vec<Vec<(usize, f32)>> = pulls.collect::<Option<_>>()?;
        let fits = new.has(BONES) && new.place_of(BONES) + 12 <= new.size;
        if !fits || nodes.len() > 256 || [pulls.len(), limbs.len()] != [new.count(); 2] {
            return None;
        }
        for (own, pulls) in new.each_mut::<12>(BONES).zip(&pulls) {
            *own = [0; 12];
            for (at, (bone, much)) in pulls.iter().enumerate() {
                own[at * 2..][..2].copy_from_slice(&to_half(*much).to_le_bytes());
                own[8 + at] = *bone as u8;
            }
        }

        // One part for each limb, since gloves and boots hide those of arms and legs.
        let mut all = BTreeMap::<u16, Vec<Corners>>::new();
        for corners in new.triangles() {
            let [a, b, c] = corners.map(|at| limbs[usize::from(at)]);
            all.entry(if b == c { b } else { a })
                .or_default()
                .push(corners);
        }
        let last = new.parts.first()?.last.clone();
        let (limbs, all): (Vec<_>, Vec<_>) = all.into_iter().unzip();
        let all = all.into_iter().map(|triangles| {
            let sorted = |mut all: Vec<u16>| {
                all.sort_unstable();
                all.dedup();
                all
            };
            let own = sorted(triangles.as_flattened().to_vec());
            let pulls: Vec<_> = own.iter().map(|at| &pulls[usize::from(*at)]).collect();
            let bones = pulls.iter().copied().flatten();
            let bones = sorted(bones.map(|(bone, _)| *bone as u16).collect());
            let of = |pulls: &Vec<(usize, f32)>| {
                let (mut much, mut which) = ([0.; 4], [0; 4]);
                for (at, (bone, own)) in pulls.iter().enumerate() {
                    much[at] = *own;
                    which[at] = bones.partition_point(|own| usize::from(*own) < *bone) as u8;
                }
                let mut bytes = [0; 16];
                bytes.copy_from_slice(much.map(f32::to_le_bytes).as_flattened());
                (bytes, which)
            };
            let (weights, which) = pulls.into_iter().map(of).unzip();
            Part {
                bones: bones.iter().flat_map(|bone| bone.to_le_bytes()).collect(),
                own,
                weights: Some(weights),
                which: Some(which),
                twice: true,
                triangles,
                last: last.clone(),
            }
        });
        new.parts = all.collect();

        let mut own = self.blocks[skin].1.get(..12)?.to_vec();
        own.extend(four(nodes.len()));
        own.extend(nodes.as_flattened());
        if self.kind(skin) == LIMBS {
            own.extend(four(limbs.len()));
            for (at, limb) in limbs.into_iter().enumerate() {
                own.extend([1, new.is_first(at).into()]);
                own.extend(limb.to_le_bytes());
            }
        }
        self.blocks[skin].1 = own;
        let mut own = Matrix::NONE.bytes().to_vec();
        own.extend(four(nodes.len()));
        own.push(1);
        for (at, bone) in bones.iter().enumerate() {
            own.extend(bone);
            let points = pulls.iter().zip(0_u16..).flat_map(|(pulls, point)| {
                let pulls = pulls.iter().filter(|(bone, _)| *bone == at);
                pulls.map(move |(_, much)| (point, *much))
            });
            let points: Vec<_> = points.collect();
            own.extend(two(points.len()));
            for (point, much) in points {
                own.extend(point.to_le_bytes());
                own.extend(much.to_le_bytes());
            }
        }
        self.blocks[data].1 = own;
        self.put(&new);
        self.remove(&old.iter().map(|shape| shape.at).collect::<Vec<_>>())
    }

    /// A block of another mesh with all that it needs, and its number here. Those in `known` are here
    /// already.
    fn copy(
        &mut self,
        other: &Self,
        at: usize,
        known: &mut BTreeMap<usize, usize>,
    ) -> Option<usize> {
        if at == NONE {
            return Some(NONE);
        }
        if let Some(new) = known.get(&at) {
            return Some(*new);
        }
        let (kind, mut own) = (other.kind(at), other.blocks.get(at)?.1.clone());
        if kind == b"BSTriShape" {
            // Without what is linked to it, and what moves it.
            let more = Rest(own.get(4..)?).number(4)?;
            let end = more.checked_mul(4)?.checked_add(12)?;
            let none = [four(0), four(NONE)].concat();
            own.splice(4..end.min(own.len()), none);
        }
        let kind = self.kind_of(kind);
        self.blocks.push((kind, own));
        let new = self.blocks.len() - 1;
        known.insert(at, new);
        for place in self.names_in(new) {
            let name = Rest(self.blocks[new].1.get(*place..)?).number(4)?;
            if let Some(name) = other.names.get(name) {
                let name = four(self.number_of(name));
                self.blocks[new].1[*place..place + 4].copy_from_slice(&name);
            }
        }
        for link in self.links(new)? {
            let to = Rest(self.blocks[new].1.get(link..)?).number(4)?;
            let to = four(self.copy(other, to, known)?);
            self.blocks[new].1[link..link + 4].copy_from_slice(&to);
        }
        Some(new)
    }

    /// For each point of a shape, the numbers of the bones that move it, and how much they do.
    pub fn pulls(&self, shape: &Shape) -> Option<Vec<Vec<(usize, f32)>>> {
        let mut all = vec![Vec::new(); shape.count()];
        for part in &shape.parts {
            let bones = part.bones.as_chunks::<2>().0;
            let four = part.weights.as_ref()?.iter().zip(part.which.as_ref()?);
            for (at, (much, which)) in part.own.iter().zip(four) {
                let much = much
                    .as_chunks()
                    .0
                    .iter()
                    .map(|own| f32::from_le_bytes(*own));
                let own = which.iter().zip(much).filter(|(_, much)| *much > 0.);
                let own = own.map(|(which, much)| {
                    let bone = bones.get(usize::from(*which))?;
                    Some((usize::from(u16::from_le_bytes(*bone)), much))
                });
                *all.get_mut(usize::from(*at))? = own.collect::<Option<_>>()?;
            }
        }
        Some(all)
    }

    /// The names of the bones of a shape, in the order of their numbers.
    pub fn bones(&self, shape: &Shape) -> Option<Vec<&[u8]>> {
        let [skin, ..] = shape.skin?;
        let mut own = self.block(skin)?;
        own.take(12)?;
        let bones = (0..own.number(4)?).map(|_| {
            let name = self.block(own.number(4)?)?.number(4)?;
            Some(&**self.names.get(name)?)
        });
        bones.collect()
    }

    /// Where the numbers of what a shape covers start, such as 32 for the body. One for each part.
    fn limbs_at(&self, shape: &Shape) -> Option<(usize, usize)> {
        let [skin, ..] = shape.skin.filter(|[skin, ..]| self.kind(*skin) == LIMBS)?;
        let own = &self.blocks[skin].1;
        let mut rest = Rest(own);
        rest.take(12)?;
        let bones = rest.number(4)?;
        rest.take(bones.checked_mul(4)?)?;
        let count = rest.number(4)?;
        let is_whole = count == shape.parts.len() && rest.0.len() == count * 4;
        is_whole.then_some((skin, own.len() - rest.0.len()))
    }

    /// For each point of a shape, the number of the part of the body that it belongs to. Empty if the
    /// mesh does not say it.
    pub fn limbs(&self, shape: &Shape) -> Vec<u16> {
        let Some((skin, start)) = self.limbs_at(shape) else {
            return Vec::new();
        };
        let mut all = vec![0; shape.count()];
        let limbs = self.blocks[skin].1[start..].as_chunks::<4>().0;
        for (part, [_, _, a, b]) in shape.parts.iter().zip(limbs) {
            for at in &part.own {
                if let Some(own) = all.get_mut(usize::from(*at)) {
                    *own = u16::from_le_bytes([*a, *b]);
                }
            }
        }
        all
    }

    /// Takes these shapes out, with all that only they need. The numbers of the others change.
    pub fn remove(&mut self, shapes: &[usize]) -> Option<()> {
        if shapes.is_empty() {
            return Some(());
        }
        let count = self.blocks.len();
        let links = (0..count).map(|at| self.links(at));
        let links = links.collect::<Option<Vec<_>>>()?;
        let to = |own: &[u8], at: usize| {
            let own = own[at..].first_chunk().copied();
            own.map_or(NONE, |own| u32::from_le_bytes(own) as usize)
        };
        let mut users = vec![Vec::new(); count];
        for (at, links) in links.iter().enumerate() {
            for link in links {
                let to = to(&self.blocks[at].1, *link);
                users.get_mut(to).into_iter().for_each(|all| all.push(at));
            }
        }
        let mut gone: Vec<_> = (0..count).map(|at| shapes.contains(&at)).collect();
        while let Some(next) = (0..count).find(|at| {
            let is_free = !users[*at].is_empty() && users[*at].iter().all(|user| gone[*user]);
            !gone[*at] && is_free && !self.kind(*at).ends_with(b"Node")
        }) {
            gone[next] = true;
        }
        let mut left = 0;
        let place = |gone: &bool| {
            left += usize::from(!gone);
            if *gone { NONE } else { left - 1 }
        };
        let places: Vec<_> = gone.iter().map(place).collect();
        for (at, links) in links.iter().enumerate().filter(|(at, _)| !gone[*at]) {
            let is_node = self.kind(at).ends_with(b"Node");
            let is_shape = self.kind(at) == b"BSTriShape";
            let own = &mut self.blocks[at].1;
            let mut lost = Vec::new();
            for link in links {
                let old = to(own, *link);
                if let Some(new) = places.get(old) {
                    own[*link..link + 4].copy_from_slice(&four(*new));
                    lost.extend((*new == NONE).then_some(*link));
                }
            }
            if lost.is_empty() {
                continue;
            }
            // Only the list of what is in a node can name them, and the one of what belongs to a thing.
            let children = Rest(own.get(4..)?).number(4)? * 4 + 8 + 4 + 4 + 52 + 4;
            let lists = [children, 4].map(|at| (at, at + 4..at + 4 + to(own, at) * 4));
            let lists = lists
                .get(if is_node { 0 } else { 1 }..)
                .filter(|_| is_node || is_shape)?;
            for link in lost.into_iter().rev() {
                let (count, _) = lists.iter().find(|(_, list)| list.contains(&link))?;
                let left = to(own, *count) - 1;
                own.drain(link..link + 4);
                own[*count..count + 4].copy_from_slice(&four(left));
            }
        }
        let mut is_gone = gone.iter();
        self.blocks.retain(|_| is_gone.next() == Some(&false));
        // The number of what is on top, and these.
        for own in self.end.as_chunks_mut::<4>().0.iter_mut().skip(1) {
            let new = places.get(u32::from_le_bytes(*own) as usize);
            *own = new.map_or(*own, |new| four(*new));
        }
        Some(())
    }

    fn kind_of(&mut self, name: &[u8]) -> u16 {
        let known = self.kinds.iter().position(|kind| kind == name);
        let at = known.unwrap_or_else(|| {
            self.kinds.push(name.to_vec());
            self.kinds.len() - 1
        });
        at as u16
    }

    /// The blocks that name a file with morphs already.
    pub fn morphs(&self) -> Vec<usize> {
        let is_one = |at: &usize| {
            let name = self.block(*at).and_then(|mut own| own.number(4));
            let name = name.and_then(|name| self.names.get(name));
            self.kind(*at) == TEXT && name.is_some_and(|name| name == MORPHS)
        };
        (0..self.blocks.len()).filter(is_one).collect()
    }

    /// Lets RaceMenu find the file with the morphs, by the first shape that has points.
    pub fn link_morphs(&mut self, shapes: &[Shape], file: &str) -> Option<()> {
        let Some(shape) = shapes.iter().find(|shape| shape.count() > 0) else {
            return Some(());
        };
        let file = self.number_of(file.as_bytes());
        self.mark(shape, TEXT, MORPHS, &four(file))
    }

    /// Says for each point of a shape that its light stays as it is.
    pub fn lock(&mut self, shape: &Shape) -> Option<()> {
        let count = shape.count();
        if count == 0 {
            return Some(());
        }
        let all: Vec<_> = [count].into_iter().chain(0..count).flat_map(four).collect();
        self.mark(shape, b"NiIntegersExtraData", LOCKED, &all)
    }

    /// Adds something to a shape that programs find by its name.
    fn mark(&mut self, shape: &Shape, kind: &[u8], name: &[u8], text: &[u8]) -> Option<()> {
        let (kind, name) = (self.kind_of(kind), self.number_of(name));
        self.blocks.push((kind, [&four(name), text].concat()));
        let new = four(self.blocks.len() - 1);
        let own = &mut self.blocks[shape.at].1;
        let more = Rest(own.get(4..)?).number(4)?;
        let end = 8 + more * 4;
        own.splice(4..8, four(more + 1));
        own.splice(end..end, new);
        Some(())
    }

    /// Nobody sees this shape.
    pub fn hide(&mut self, shape: &Shape) -> Option<()> {
        let own = &mut self.blocks[shape.at].1;
        let more = Rest(own.get(4..)?).number(4)?;
        // Behind its name, what is linked to it, and what moves it.
        *own.get_mut(12 + more * 4)? |= 1;
        Some(())
    }
}

impl Shape {
    pub fn count(&self) -> usize {
        self.points.len() / self.size
    }

    /// Whether each point has this.
    pub fn has(&self, what: u32) -> bool {
        self.about >> 44 & 1 << what != 0
    }

    /// Where in each point this is.
    pub fn place_of(&self, what: u32) -> usize {
        let place = (self.about >> (4 * what + 4) & 0xF) as usize * 4;
        if what == PLACE { 0 } else { place }
    }

    /// This of each point, if they have it.
    pub fn each<const N: usize>(&self, what: u32) -> impl Iterator<Item = &[u8; N]> {
        let all = self.points.chunks_exact(self.size);
        let all = all.filter(move |_| self.has(what));
        all.filter_map(move |own| own[self.place_of(what)..].first_chunk())
    }

    pub fn each_mut<const N: usize>(&mut self, what: u32) -> impl Iterator<Item = &mut [u8; N]> {
        let (has, place) = (self.has(what), self.place_of(what));
        let all = self.points.chunks_exact_mut(self.size).filter(move |_| has);
        all.filter_map(move |own| own[place..].first_chunk_mut())
    }

    /// Whether a part has other bones than the one before.
    fn is_first(&self, part: usize) -> bool {
        part == 0 || self.parts[part].bones != self.parts[part - 1].bones
    }

    /// Moves its points to these places.
    pub fn place(&mut self, points: Vec<[f32; 3]>) {
        for (own, point) in self.each_mut::<12>(PLACE).zip(points) {
            own.copy_from_slice(point.map(f32::to_le_bytes).as_flattened());
        }
    }

    pub fn triangles(&self) -> Vec<Corners> {
        let parts = self.parts.iter();
        parts.flat_map(|part| &part.triangles).copied().collect()
    }
}

/// How something is turned, scaled and moved, in this order.
struct Matrix {
    turn: [f32; 9],
    far: [f32; 3],
    scale: f32,
}

impl Matrix {
    const NONE: Self = Self {
        turn: [1., 0., 0., 0., 1., 0., 0., 0., 1.],
        far: [0.; 3],
        scale: 1.,
    };

    fn read(bytes: &[u8]) -> Option<Self> {
        let own = bytes.as_chunks().0.iter();
        let own: Vec<_> = own.map(|own| f32::from_le_bytes(*own)).collect();
        let [turn @ .., x, y, z, scale] = <[f32; 13]>::try_from(own).ok()?;
        let far = [x, y, z];
        Some(Self { turn, far, scale })
    }

    /// Both at once, with the other one first.
    fn after(&self, other: &Self) -> Self {
        let row =
            |n: usize, by: [f32; 3]| (0..3).map(|i| self.turn[n * 3 + i] * by[i]).sum::<f32>();
        let line = |i: usize| [0, 3, 6].map(|n| other.turn[n + i]);
        let far = other.far.map(|far| far * self.scale);
        Self {
            turn: std::array::from_fn(|at| row(at / 3, line(at % 3))),
            far: std::array::from_fn(|n| self.far[n] + row(n, far)),
            scale: self.scale * other.scale,
        }
    }

    fn bytes(&self) -> Vec<u8> {
        let all = self.turn.iter().chain(&self.far).chain([&self.scale]);
        all.flat_map(|own| own.to_le_bytes()).collect()
    }
}

/// The middle of a shape, and how far it goes from there.
fn around(shape: &Shape) -> Vec<u8> {
    let points = || {
        let all = shape.each::<12>(PLACE);
        all.map(|own| [0, 1, 2].map(|i| f32::from_le_bytes([0, 1, 2, 3].map(|n| own[i * 4 + n]))))
    };
    let end = |i: usize, most: fn(f32, f32) -> f32| points().map(|own| own[i]).reduce(most);
    let middle = [0, 1, 2].map(|i| {
        let ends = end(i, f32::min).zip(end(i, f32::max));
        ends.map_or(0., |(low, high)| (low + high) / 2.)
    });
    let far = points().map(|own| (0..3).map(|i| (own[i] - middle[i]).powi(2)).sum::<f32>());
    let far = far.fold(0., f32::max).sqrt();
    let all = middle.into_iter().chain([far]);
    all.flat_map(f32::to_le_bytes).collect()
}

/// A number of 16 bits, the closest one. If two are, the even one.
pub fn to_half(number: f32) -> u16 {
    let sign = if number.is_sign_negative() { 0x8000 } else { 0 };
    let size = number.abs();
    if size.is_nan() {
        return sign | 0x7fff;
    }
    // Below this, all numbers have the same distance.
    let power = (size.to_bits() >> 23) as i32 - 127;
    let step = 2_f32.powi(power.max(-14) - 10);
    let steps = (size / step).round_ties_even() as u32;
    let base = (power.max(-14) + 14) as u32 * 1024;
    sign | base.saturating_add(steps).min(0x7c00) as u16
}

#[cfg(test)]
impl Nif {
    /// All that hangs on the first block, without the numbers of the blocks and names, which can be in
    /// another order.
    pub fn tree(&self) -> Vec<u8> {
        self.branch(0)
    }

    fn branch(&self, at: usize) -> Vec<u8> {
        let Some((_, own)) = self.blocks.get(at) else {
            return Vec::new();
        };
        let kind = self.kind(at);
        let names = self.names_in(at);
        let links = self.links(at).unwrap();
        let (mut all, mut rest) = (kind.to_vec(), Rest(own));
        while !rest.0.is_empty() {
            let here = own.len() - rest.0.len();
            let number = |rest: &mut Rest| rest.number(4).unwrap();
            if names.contains(&here) {
                let name = self.names.get(number(&mut rest));
                all.extend(name.into_iter().flatten().chain(b";"));
            } else if links.contains(&here) {
                let to = number(&mut rest);
                // Bones are named by what they move, and would lead back to it.
                let is_bone = kind == LIMBS && self.kind(to).ends_with(b"Node");
                all.extend(if is_bone {
                    b"bone".to_vec()
                } else {
                    self.branch(to)
                });
            } else {
                all.extend(rest.take(1).unwrap());
            }
        }
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROBE: &[u8] = include_bytes!("../tests/made/robe.nif");

    #[test]
    fn a_mesh_without_a_change_stays_the_same() {
        let mut nif = Nif::read(ROBE).unwrap();
        assert!(nif.write() == ROBE);
        let mut shapes = nif.shapes().unwrap();
        for shape in &mut shapes {
            nif.put(shape);
            let gone = vec![false; shape.count()];
            nif.cut(shape, &gone).unwrap();
        }
        nif.remove(&[]).unwrap();
        let new = nif.write();
        let first = new.iter().zip(ROBE).position(|(a, b)| a != b);
        assert_eq!((new.len(), first), (ROBE.len(), None));
        // Without one of them, the others are as before.
        nif.remove(&[shapes[2].at]).unwrap();
        let tree = nif.tree();
        let has = |name: &[u8]| tree.windows(name.len()).any(|own| own == name);
        assert!(has(b"Robe;") && has(b"Belt;") && has(b"Skin;") && !has(b"Pouch;"));
        assert_eq!(nif.shapes().unwrap().len(), 3);
    }
}

#[test]
fn two_turns_at_once_are_one_after_the_other() {
    let to = |by: &Matrix, at: [f32; 3]| {
        let row = |n: usize| (0..3).map(|i| by.turn[n * 3 + i] * at[i]).sum::<f32>();
        [0, 1, 2].map(|n| row(n) * by.scale + by.far[n])
    };
    // A quarter around what goes up, and one around what goes ahead.
    let first = Matrix {
        turn: [0., -1., 0., 1., 0., 0., 0., 0., 1.],
        far: [1., 2., 3.],
        scale: 2.,
    };
    let then = Matrix {
        turn: [0., 0., 1., 0., 1., 0., -1., 0., 0.],
        far: [-4., 0., 5.],
        scale: 0.5,
    };
    let both = Matrix::read(&then.after(&first).bytes()).unwrap();
    for at in [[0.; 3], [1., 0., 0.], [3., -7., 11.]] {
        assert_eq!(to(&both, at), to(&then, to(&first, at)));
    }
}
