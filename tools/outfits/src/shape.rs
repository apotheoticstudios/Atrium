//! The mesh that a build will make, for a window that shows it before that. Its points are where
//! BodySlide moves them to, and what it cuts off is gone.
//! shortcut: it keeps the normals of the mesh before, so its light is a little off. Compute them if
//! somebody can see that.
use crate::mesh::Point;
use crate::nif::{Rest, head_in};
use crate::plan::Build;
use crate::project::{Project, Set};
use crate::size::{sliders, values};
use std::ops::Range;
use std::{fs, io};

/// For a heavy body, as in all pictures. `None` if this cannot tell how it will look.
pub fn shaped(project: &Project, build: &Build, set: &Set) -> io::Result<Option<Vec<u8>>> {
    let source = project.shapes(set).filter(|file| file.is_file());
    let Some(mut file) = source.map(fs::read).transpose()? else {
        return Ok(None);
    };
    let ((sliders, names), values) = (sliders(project, set)?, values(build)?);
    let change = |shape: &str, points: &mut [Point]| {
        let mut gone = vec![false; points.len()];
        let shape = names.get(shape).map_or(shape, |name| name);
        for (name, slider) in sliders.get(shape).into_iter().flatten() {
            let share = slider.heavy(values.get(name));
            match slider.cuts {
                None => slider.shift(points, share),
                Some(ticked) if ticked || share > 0. || set.off.contains(name) => {
                    let cut = slider.moves.iter().filter(|(_, far)| *far != [0.; 3]);
                    for (at, _) in cut {
                        if let Some(gone) = gone.get_mut(usize::from(*at)) {
                            *gone = true;
                        }
                    }
                }
                Some(_) => (),
            }
        }
        gone
    };
    Ok(reshape(&mut file, change).map(|()| file))
}

/// Where a shape has its points and triangles in the file.
struct Place {
    name: String,
    /// The first point, how many bytes each one has, and how many there are.
    points: (usize, usize, usize),
    triangles: Vec<Range<usize>>,
}

/// Lets `change` move the points of each shape, by its name, and say which of them are cut off.
fn reshape(file: &mut [u8], change: impl Fn(&str, &mut [Point]) -> Vec<bool>) -> Option<()> {
    for place in places(file)? {
        let (first, size, count) = place.points;
        let place_of = |at: usize| first + at * size..first + at * size + 12;
        let read = |at: usize| {
            let own = file[place_of(at)].as_chunks().0;
            [own[0], own[1], own[2]].map(f32::from_le_bytes)
        };
        let mut points: Vec<_> = (0..count).map(read).collect();
        let gone = change(&place.name, &mut points);
        // Points that no triangle has would still count for how large the whole thing is.
        let kept = gone.iter().position(|gone| !gone).unwrap_or(0);
        for at in 0..count {
            let point = points[if gone[at] { kept } else { at }];
            file[place_of(at)].copy_from_slice(point.map(f32::to_le_bytes).as_flattened());
        }
        for triangles in place.triangles {
            for corners in file[triangles]
                .as_chunks_mut::<2>()
                .0
                .as_chunks_mut::<3>()
                .0
            {
                let is_gone = |at: &[u8; 2]| gone.get(usize::from(u16::from_le_bytes(*at)));
                if corners.iter().any(|at| is_gone(at) == Some(&true)) {
                    // Without a side it has nothing to see.
                    corners.fill((kept as u16).to_le_bytes());
                }
            }
        }
    }
    Some(())
}

/// `None` if it is no mesh for the Special Edition. The layout is the public description of the
/// NifTools project, nif.xml.
fn places(file: &[u8]) -> Option<Vec<Place>> {
    let head = head_in(file)?;
    let mut end = usize::try_from(head.end).ok()?;
    let mut blocks = Vec::new();
    for (kind, size) in &head.blocks {
        let start = end;
        end = start.checked_add(usize::try_from(*size).ok()?)?;
        blocks.push((&**kind, start..end));
        file.get(start..end)?;
    }
    let mut all = Vec::new();
    for (kind, own) in &blocks {
        match *kind {
            b"BSTriShape" | b"BSSubIndexTriShape" => (),
            // Of the older Skyrim.
            b"NiTriShape" | b"NiTriStrips" => return None,
            _ => continue,
        }
        let mut rest = Rest(&file[own.clone()]);
        let name = head.names.get(rest.number(4)?);
        let more = rest.number(4)?;
        // What is linked to it, where it is, and how far it goes.
        rest.take(more.checked_mul(4)?.checked_add(4 + 4 + 52 + 4 + 16)?)?;
        let skin = rest.number(4)?;
        rest.take(8)?;
        let about = rest.take(8)?;
        let (corners, count) = (rest.number(2)? * 6, rest.number(2)?);
        let mut place = Place {
            name: String::from_utf8_lossy(name.map_or(&[], |name| name)).into_owned(),
            points: (0, 0, 0),
            triangles: Vec::new(),
        };
        if rest.number(4)? > 0 {
            let first = own.end - rest.0.len();
            let size = usize::from(about[0] & 0xF) * 4;
            rest.take(count * size)?;
            let start = own.end - rest.0.len();
            rest.take(corners)?;
            place.points = (first, size, count);
            place.triangles.push(start..start + corners);
        } else {
            // One with bones has them in another block.
            let Some((_, skin)) = blocks.get(skin) else {
                continue;
            };
            let part = Rest(file[skin.clone()].get(4..)?).number(4)?;
            let (_, own) = blocks
                .get(part)
                .filter(|(kind, _)| *kind == b"NiSkinPartition")?;
            in_parts(file, own, &mut place)?;
        }
        if place.points.1 < 12 {
            return None;
        }
        all.push(place);
    }
    Some(all)
}

fn in_parts(file: &[u8], own: &Range<usize>, place: &mut Place) -> Option<()> {
    let mut rest = Rest(&file[own.clone()]);
    let parts = rest.number(4)?;
    let (length, size) = (rest.number(4)?, rest.number(4)?);
    rest.take(8)?;
    place.points = (own.end - rest.0.len(), size, length.checked_div(size)?);
    rest.take(length)?;
    for _ in 0..parts {
        let mut next = || rest.number(2);
        let [points, corners] = [next()?, next()? * 3];
        let [bones, strips, weights] = [next()?, next()?, next()?];
        rest.take(bones * 2)?;
        for size in [2, 4 * weights] {
            let is_there = rest.number(1)? != 0;
            rest.take(if is_there { points * size } else { 0 })?;
        }
        let lengths: Option<Vec<_>> = (0..strips).map(|_| rest.number(2)).collect();
        let in_strips: usize = lengths?.iter().sum();
        if rest.number(1)? != 0 {
            rest.take(2 * if strips > 0 { in_strips } else { corners })?;
        }
        let is_there = rest.number(1)? != 0;
        rest.take(if is_there { points * weights } else { 0 })?;
        rest.take(2 + 8)?;
        // These count the points of the whole shape, and those before only the own ones.
        let start = own.end - rest.0.len();
        rest.take(corners * 2)?;
        place.triangles.push(start..start + corners * 2);
    }
    Some(())
}
