//! Reads the names in a mesh: shapes, bones and files for physics. They tell which set made it.
use std::collections::BTreeSet;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

/// `None` if this is no mesh of Skyrim.
pub fn names(file: &Path) -> Option<BTreeSet<Vec<u8>>> {
    let names = start(&mut File::open(file).ok()?)?.names;
    Some(names.into_iter().collect())
}

/// Whether a mesh with these names moves with FSMP.
pub fn moves(names: &BTreeSet<Vec<u8>>) -> bool {
    names.contains(&b"HDT Skinned Mesh Physics Object"[..])
}

/// The file in Data that says how the cloth of this mesh moves.
pub fn physics(file: &Path) -> Option<String> {
    let names = names(file).filter(moves)?;
    let mut names = names.iter().filter_map(|name| str::from_utf8(name).ok());
    let is_file = |name: &&str| {
        let end = name.len().checked_sub(4).and_then(|at| name.get(at..));
        end.is_some_and(|end| end.eq_ignore_ascii_case(".xml")) && !name.contains(char::is_control)
    };
    let name = names.find(is_file)?.replace('/', "\\");
    let name = name.trim_start_matches('\\');
    // Some begin with the folder itself.
    let is_data = name
        .get(..5)
        .is_some_and(|start| start.eq_ignore_ascii_case("data\\"));
    Some(if is_data { &name[5..] } else { name }.to_owned())
}

/// Parts of the body that an outfit can cover or bring along: the number that Skyrim gives them, a
/// bone in them, and what they are called.
const LIMBS: [(usize, &[u8], &str); 4] = [
    (33, b"Hand [", "hands"),
    (34, b"Forearm [", "arms"),
    (37, b"Foot [", "feet"),
    (38, b"Calf [", "legs"),
];

/// The parts that the mesh of a mod has and the new one has not. They can be invisible in the game.
/// Both the part and its bones have to be gone, since some makers count the arms as a part of the body.
pub fn lost(old: &Path, new: &Path) -> Option<Vec<&'static str>> {
    let (old, new) = (limbs(old)?, limbs(new)?);
    let both = LIMBS.iter().zip(old.into_iter().zip(new));
    let lost = both.filter(|(_, (old, new))| *old == (true, true) && *new == (false, false));
    Some(lost.map(|((.., name), _)| *name).collect())
}

/// Whether it has each of the parts, and whether it has their bones.
fn limbs(file: &Path) -> Option<[(bool, bool); 4]> {
    let mut file = File::open(file).ok()?;
    let head = start(&mut file)?;
    let (mut at, mut parts) = (head.end, Vec::new());
    for (kind, size) in head.blocks {
        if kind == b"BSDismemberSkinInstance" {
            let mut skin = Vec::new();
            file.seek(SeekFrom::Start(at)).ok()?;
            file.by_ref().take(size).read_to_end(&mut skin).ok()?;
            parts.extend(parts_in(&skin)?);
        }
        at += size;
    }
    let has = |bone: &[u8]| {
        let mut names = head.names.iter();
        names.any(|name| name.windows(bone.len()).any(|part| part == bone))
    };
    Some(LIMBS.map(|(part, bone, _)| (parts.contains(&part), has(bone))))
}

/// The numbers of the parts of the body that one shape has (`BSDismemberSkinInstance`).
fn parts_in(skin: &[u8]) -> Option<Vec<usize>> {
    let mut rest = Rest(skin);
    // Three links to other blocks, and one to each bone.
    rest.take(12)?;
    let bones = rest.number(4)?;
    rest.take(bones.checked_mul(4)?)?;
    let count = rest.number(4)?;
    let part = |_| rest.take(2).and_then(|_| rest.number(2));
    (0..count).map(part).collect()
}

/// Whether a mesh has its end, or was cut off. `None` if this is no mesh of Skyrim.
pub fn whole(file: &Path) -> Option<bool> {
    let mut file = File::open(file).ok()?;
    let head = start(&mut file)?;
    let end = head.end + head.blocks.iter().map(|(_, size)| size).sum::<u64>();
    let mut rest = Vec::new();
    file.seek(SeekFrom::Start(end)).ok()?;
    file.read_to_end(&mut rest).ok()?;
    // How many roots it has, and then which these are.
    let mut last = Rest(&rest);
    let roots = last.number(4);
    Some(roots.is_some_and(|roots| last.0.len() == roots * 4))
}

/// What is before the shapes themselves.
pub struct Head {
    /// Blocks name them by their place here.
    pub names: Vec<Vec<u8>>,
    /// Where it ends, and the first block starts.
    pub end: u64,
    /// The kind of each block, and its size.
    pub blocks: Vec<(Vec<u8>, u64)>,
}

fn start(file: &mut File) -> Option<Head> {
    let mut bytes = Vec::new();
    // The names are at the start, before the shapes themselves. Nearly always the first part has all.
    [64 << 10, 4 << 20].into_iter().find_map(|part| {
        file.by_ref().take(part).read_to_end(&mut bytes).ok()?;
        head_in(&bytes)
    })
}

pub fn head_in(bytes: &[u8]) -> Option<Head> {
    // An archive can have a whole mesh near its start.
    let line = bytes.iter().position(|b| *b == b'\n');
    let line = line.filter(|_| bytes.starts_with(b"Gamebryo"))?;
    let mut rest = Rest(&bytes[line + 1..]);
    let (version, _endian, user) = (rest.number(4)?, rest.number(1)?, rest.number(4)?);
    let (blocks, stream) = (rest.number(4)?, rest.number(4)?);
    // Skyrim and Skyrim Special Edition.
    if (version, user) != (0x1402_0007, 12) || !matches!(stream, 83 | 100) {
        return None;
    }
    for _ in 0..3 {
        rest.text(1)?;
    }
    let names = (0..rest.number(2)?).map(|_| rest.text(4));
    let names = names.collect::<Option<Vec<_>>>()?;
    // The kind and the size of each block.
    let mut kinds = Rest(rest.take(blocks.checked_mul(2)?)?);
    let mut sizes = Rest(rest.take(blocks.checked_mul(4)?)?);
    let block = |_| {
        // The highest bit is for something else.
        let kind = kinds.number(2)? & 0x7fff;
        let kind = names.get(kind).copied().unwrap_or_default();
        Some((kind.to_vec(), sizes.number(4)? as u64))
    };
    let blocks = (0..blocks).map(block).collect::<Option<_>>()?;
    let (count, _longest) = (rest.number(4)?, rest.number(4)?);
    let names = (0..count).map(|_| Some(rest.text(4)?.to_vec()));
    let names = names.collect::<Option<_>>()?;
    let groups = rest.number(4)?;
    rest.take(groups.checked_mul(4)?)?;
    Some(Head {
        names,
        end: (bytes.len() - rest.0.len()) as u64,
        blocks,
    })
}

pub struct Rest<'a>(pub &'a [u8]);

impl<'a> Rest<'a> {
    pub fn take(&mut self, length: usize) -> Option<&'a [u8]> {
        let (taken, rest) = self.0.split_at_checked(length)?;
        self.0 = rest;
        Some(taken)
    }

    /// The lowest byte comes first.
    pub fn number(&mut self, bytes: usize) -> Option<usize> {
        let bytes = self.take(bytes)?.iter().rev();
        Some(bytes.fold(0, |all, byte| all << 8 | usize::from(*byte)))
    }

    /// A text with its length before it.
    pub fn text(&mut self, bytes: usize) -> Option<&'a [u8]> {
        let length = self.number(bytes)?;
        self.take(length)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_broken_mesh_ends_without_a_crash() {
        let mut mesh = b"Gamebryo File Format, Version 20.2.0.7\n".to_vec();
        mesh.extend([7, 0, 2, 20, 1, 12, 0, 0, 0, 1, 0, 0, 0, 100, 0, 0, 0]);
        mesh.extend([0, 1, b'x', 0]);
        mesh.extend([1, 0, 1, 0, 0, 0, b'N']);
        // The kind of the only shape, and its size.
        mesh.extend([0, 0, 9, 1, 0, 0]);
        mesh.extend([2, 0, 0, 0, 4, 0, 0, 0]);
        mesh.extend(b"\x04\0\0\0Body\x03\0\0\0Bra");
        // One group.
        mesh.extend([1, 0, 0, 0, 7, 7, 7, 7]);
        let head = head_in(&mesh).unwrap();
        assert_eq!(
            (head.end, head.blocks),
            (mesh.len() as u64, vec![(b"N".to_vec(), 265)])
        );
        assert_eq!(head.names, [&b"Body"[..], b"Bra"]);
        // Fallout 4 has another number there, and Skyrim's others are 12 and 20.2.0.7.
        for at in [40, 44, 52] {
            let mut other = mesh.clone();
            other[at] += 30;
            assert!(head_in(&other).is_none(), "{at}");
        }
        for end in 0..mesh.len() {
            assert!(head_in(&mesh[..end]).is_none());
            let mut wrong = mesh.clone();
            wrong[end] = 255;
            head_in(&wrong);
        }
    }

    #[test]
    fn a_broken_skin_ends_without_a_crash() {
        let mut skin = vec![0; 12];
        // Two bones and two parts, each with flags before it.
        skin.extend([2, 0, 0, 0, 9, 9, 9, 9, 9, 9, 9, 9]);
        skin.extend([2, 0, 0, 0, 1, 1, 32, 0, 1, 1, 130, 0]);
        assert_eq!(parts_in(&skin), Some(vec![32, 130]));
        for end in 0..skin.len() {
            assert_eq!(parts_in(&skin[..end]), None);
            let mut wrong = skin.clone();
            wrong[end] = 255;
            parts_in(&wrong);
        }
    }
}
