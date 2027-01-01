//! Builds an outfit as BodySlide does: moves its points, computes its light, cuts parts off, and
//! writes its morphs. How is taken from BodySlide and its library nifly (github.com/ousnius, GPL-3.0,
//! read at ab89954 and 47993ec), so that both make the same. An outfit with anything that this does
//! not know is left to BodySlide.
use crate::blocks::{NORMAL, Nif, PLACE, Shape, TANGENT, TEXTURE, to_half};
use crate::mesh::{Point, from_half};
use crate::plan::Build;
use crate::project::{Light, Project, Set, local};
use crate::shape::{Change, point};
use crate::size::{Kind, Slider, Values};
use std::collections::HashMap;
use std::path::Path;
use std::{fs, io};

/// Builds a set into this folder, and says what moved in it. `None` if BodySlide has to do it.
pub fn make<'a>(
    project: &Project,
    build: &Build,
    set: &'a Set,
    values: &HashMap<String, Values>,
    output: &Path,
) -> io::Result<Option<Change<'a>>> {
    let is_odd = set.odd || build.extended || project.extended.contains(&set.name);
    let source = project.source(set).ok().flatten().filter(|_| !is_odd);
    let morphs = set.output.clone() + ".tri";
    // This can be another kind of file, such as one for the expressions of a face.
    let old = fs::read(output.join(local(&morphs))).unwrap_or_default();
    let is_other = !old.is_empty() && !old.starts_with(b"PIRT");
    let change = Change::of(project, set).ok();
    let (Some(source), Some(change), false) = (source, change, is_other) else {
        return Ok(None);
    };
    let Some(all) = files(&source, set, &change, values, morphs) else {
        return Ok(None);
    };
    for (name, own) in all {
        let file = output.join(local(&name));
        let made = fs::create_dir_all(file.parent().unwrap_or(output));
        made.and_then(|()| put(&file, &own)).map_err(|why| {
            let why = format!("{} could not be saved: {why}", file.display());
            io::Error::other(why)
        })?;
    }
    Ok(Some(change))
}

/// Writes a new file, never into the one that is there: Atrium's library can have that one too, under
/// another name, and would lose it. Half a file is worse than none.
fn put(file: &Path, own: &[u8]) -> io::Result<()> {
    match fs::remove_file(file) {
        Err(why) if why.kind() != io::ErrorKind::NotFound => return Err(why),
        _ => (),
    }
    let done = fs::write(file, own);
    if done.is_err() {
        let _ = fs::remove_file(file);
    }
    done
}

/// BodySlide writes into the files that are there, so it gets copies. See `put`.
pub fn own(file: &Path) -> io::Result<()> {
    match fs::read(file) {
        Err(why) if why.kind() == io::ErrorKind::NotFound => Ok(()),
        old => put(file, &old?),
    }
}

/// Whether this can make something from a finished mesh. BodySlide could not help with one of these.
pub fn can(file: &[u8]) -> bool {
    let check = || {
        let mut nif = Nif::read(file)?;
        let mut shapes = nif.shapes()?;
        nif.link_morphs(&shapes, "")?;
        for shape in &mut shapes {
            let is_name = shape.name.is_ascii() && (1..=255).contains(&shape.name.len());
            let locked = nif.is_in_texture(shape)?;
            is_name.then(|| {
                light(
                    shape,
                    Light {
                        locked,
                        smooth: true,
                    },
                )
            })??;
        }
        Some(())
    };
    check().is_some()
}

/// Its files by their names, as they are written.
pub fn files(
    file: &[u8],
    set: &Set,
    change: &Change,
    values: &HashMap<String, Values>,
    morphs: String,
) -> Option<Vec<(String, Vec<u8>)>> {
    let source = Nif::read(file)?;
    let shapes = source.shapes()?;
    // Those that the set knows. Of two with one name, the first counts.
    let known = change.names.keys().map(|name| {
        let place = shapes
            .iter()
            .position(|shape| shape.name == name.as_bytes());
        // Its names can be in the letters of another language.
        name.is_ascii().then(|| Some((name, place?)))
    });
    let known: Vec<_> = known.collect::<Option<_>>()?;
    let known: Vec<_> = known.into_iter().flatten().collect();
    let heavy = if set.weights { &[0, 1][..] } else { &[1] };
    let (mut all, mut lists) = (Vec::new(), Vec::new());
    for (mesh, heavy) in set.meshes().into_iter().zip(heavy) {
        let (mut nif, mut shapes) = (source.clone(), shapes.clone());
        let mut empty = Vec::new();
        for (name, at) in &known {
            let shape = &mut shapes[*at];
            let mut points = places(shape);
            let gone = change.apply(name, *heavy, values, &mut points);
            shape.place(points);
            let mut points = on_texture(shape);
            for (name, slider) in change.sliders(name) {
                if slider.kind == Kind::Texture {
                    slider.shift(&mut points, slider.on(*heavy, values.get(name)));
                }
            }
            for (own, point) in shape.each_mut::<4>(TEXTURE).zip(points) {
                let point = point.map(|own| to_half(own).to_le_bytes());
                own.copy_from_slice(point.as_flattened());
            }
            // The file for the morphs has no room for a longer name.
            let is_long = |name: &str| name.len() > 255;
            if is_long(name) || change.sliders(name).iter().any(|(name, _)| is_long(name)) {
                return None;
            }
            let own = set.light.get(*name).copied().unwrap_or_default();
            let locked = own.locked || nif.is_in_texture(shape)?;
            light(shape, Light { locked, ..own })?;
            nif.put(shape);
            if set.keeps && !gone.contains(&false) {
                nif.hide(shape)?;
            } else {
                nif.cut(shape, &gone)?;
            }
            empty.extend((shape.count() == 0 && gone.contains(&true)).then_some(shape.at));
            if *heavy == 1 && shape.count() > 0 {
                lists.push((name.as_str(), Moved::of(change.sliders(name), &gone)));
            }
        }
        if set.morphs {
            empty.extend(nif.morphs());
            let folder = morphs.to_ascii_lowercase().rfind("meshes\\");
            nif.link_morphs(&shapes, &morphs[folder.map_or(0, |at| at + 7)..])?;
            // Or RaceMenu makes new light when it moves them.
            for (name, at) in &known {
                if set.light.get(*name).is_some_and(|own| own.locked) {
                    nif.lock(&shapes[*at])?;
                }
            }
        }
        nif.remove(&empty)?;
        all.push((mesh, nif.write()));
    }
    all.extend(set.morphs.then(|| (morphs, tri(&lists))));
    Some(all)
}

fn places(shape: &Shape) -> Vec<Point> {
    let all = shape.each::<12>(PLACE);
    all.map(|own| point(own)).collect()
}

/// Empty if it has no texture.
fn on_texture(shape: &Shape) -> Vec<[f32; 2]> {
    let half = |own: [u8; 2]| from_half(u16::from_le_bytes(own));
    let all = shape.each::<4>(TEXTURE);
    all.map(|[a, b, c, d]| [half([*a, *b]), half([*c, *d])])
        .collect()
}

fn minus(a: Point, b: Point) -> Point {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: Point, b: Point) -> Point {
    let own = |i: usize, n: usize| a[i] * b[n] - a[n] * b[i];
    [own(1, 2), own(2, 0), own(0, 1)]
}

fn dot(a: Point, b: Point) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn times(a: Point, b: f32) -> Point {
    a.map(|own| own * b)
}

fn add(a: &mut Point, b: Point) {
    (0..3).for_each(|i| a[i] += b[i]);
}

/// With the length 1, if it has one.
fn unit(a: Point) -> Point {
    let length = dot(a, a).sqrt();
    a.map(|own| own / if length == 0. { 1. } else { length })
}

fn byte(number: f32) -> u8 {
    ((number + 1.) / 2. * 255.).round() as u8
}

/// The light of each point: where it looks, and how the texture lies there. Where it looks can be
/// locked, such as when a texture for the whole body says it.
fn light(shape: &mut Shape, how: Light) -> Option<()> {
    let (normal, tangent) = (shape.place_of(NORMAL), shape.place_of(TANGENT));
    let (points, triangles) = (places(shape), shape.triangles());
    let triangles: Vec<_> = triangles.iter().map(|all| all.map(usize::from)).collect();
    if !how.locked {
        // A new one would need more room in each point.
        if !shape.has(NORMAL) {
            return None;
        }
        let all = normals(&points, &triangles, how.smooth);
        for (own, looks) in shape.each_mut::<3>(NORMAL).zip(all) {
            *own = looks.map(byte);
        }
    }
    if !shape.has(NORMAL) || !shape.has(TEXTURE) {
        return Some(());
    }
    if !shape.has(TANGENT) {
        return None;
    }
    let on_texture = on_texture(shape);
    let mut ways = vec![[[0.; 3]; 2]; points.len()];
    for [a, b, c] in triangles {
        let (one, other) = (minus(points[b], points[a]), minus(points[c], points[a]));
        let on = |at: usize| [0, 1].map(|i| on_texture[at][i] - on_texture[a][i]);
        let ([s1, t1], [s2, t2]) = (on(b), on(c));
        let turn = if s1 * t2 - s2 * t1 >= 0. { 1. } else { -1. };
        let down = [0, 1, 2].map(|i| (s1 * other[i] - s2 * one[i]) * turn);
        let along = [0, 1, 2].map(|i| (t2 * one[i] - t1 * other[i]) * turn);
        for at in [a, b, c] {
            add(&mut ways[at][0], unit(down));
            add(&mut ways[at][1], unit(along));
        }
    }
    for (own, [down, along]) in shape.points.chunks_exact_mut(shape.size).zip(ways) {
        let looks = [0, 1, 2].map(|i| f32::from(own[normal + i]) / 255. * 2. - 1.);
        let straight = |way: Point, to: Point| minus(way, times(to, dot(to, way)));
        let (down, along) = if down == [0.; 3] || along == [0.; 3] {
            let down = [looks[1], looks[2], looks[0]];
            (down, cross(looks, down))
        } else {
            let down = unit(straight(unit(down), looks));
            let along = straight(straight(unit(along), looks), down);
            (down, unit(along))
        };
        own[tangent..tangent + 3].copy_from_slice(&down.map(byte));
        own[12..16].copy_from_slice(&along[0].to_le_bytes());
        own[normal + 3] = byte(along[1]);
        own[tangent + 3] = byte(along[2]);
    }
    Some(())
}

/// Where each point looks. Those at the same place are the seam of a texture, and look the same way if
/// they nearly do, if this is wanted.
fn normals(points: &[Point], triangles: &[[usize; 3]], smooth: bool) -> Vec<Point> {
    let mut all = vec![[0.; 3]; points.len()];
    for corners in triangles {
        let [a, b, c] = corners.map(|at| points[at]);
        let looks = cross(minus(b, a), minus(c, a));
        corners.iter().for_each(|at| add(&mut all[*at], looks));
    }
    all.iter_mut().for_each(|own| *own = unit(*own));
    let seams = if smooth { seams(points) } else { vec![] };
    for same in seams {
        let looks = |one: &usize| {
            let own = all[*one];
            let mut sum = own;
            for other in same.iter().filter(|other| *other != one) {
                let other = all[*other];
                let near = dot(unit(own), unit(other));
                if near > 1. || near != 0. && near.acos() < 60_f32.to_radians() {
                    add(&mut sum, other);
                }
            }
            unit(sum)
        };
        let new: Vec<_> = same.iter().map(looks).collect();
        same.iter()
            .zip(new)
            .for_each(|(at, looks)| all[*at] = looks);
    }
    all
}

/// The points that are at the same place.
fn seams(points: &[Point]) -> Vec<Vec<usize>> {
    let largest = points
        .iter()
        .flatten()
        .fold(0_f32, |all, own| all.max(own.abs()));
    let near = 0.0001 * 0.01 * largest;
    let mut order: Vec<_> = (0..points.len()).collect();
    order.sort_by(|a, b| points[*a][0].total_cmp(&points[*b][0]));
    let mut used = vec![false; points.len()];
    let mut all = Vec::new();
    for (at, one) in order.iter().enumerate() {
        if used[at] {
            continue;
        }
        let mut same = vec![*one];
        for (next, other) in order.iter().enumerate().skip(at + 1) {
            let far = minus(points[*other], points[*one]);
            if far[0] >= near {
                break;
            }
            if !used[next] && far[1].abs() < near && far[2].abs() < near {
                used[next] = true;
                same.push(*other);
            }
        }
        if same.len() > 1 {
            all.push(same);
        }
    }
    all
}

/// The morphs of one shape: their names, and how far each moves which points.
#[derive(Default)]
struct Moved<'a> {
    points: Vec<(&'a str, Vec<(u16, Point)>)>,
    on_texture: Vec<(&'a str, Vec<(u16, Point)>)>,
}

impl<'a> Moved<'a> {
    fn of(sliders: &'a [(String, Slider)], gone: &[bool]) -> Self {
        let mut all = Self::default();
        for (name, slider) in sliders {
            let list = match slider.kind {
                Kind::Shape => &mut all.points,
                Kind::Texture => &mut all.on_texture,
                Kind::Cut(_) => continue,
            };
            let mut far = vec![[0.; 3]; gone.len()];
            slider.shift(&mut far, 1.);
            if slider.kind == Kind::Texture {
                far.iter_mut().for_each(|far| far[2] = 0.);
            }
            let left = far.into_iter().zip(gone).filter(|(_, gone)| !**gone);
            let left = (0..).zip(left.map(|(far, _)| far));
            let moves = |far: &Point| far.iter().any(|own| own.abs() >= 0.0001);
            let left: Vec<_> = left.filter(|(_, far)| moves(far)).collect();
            if !left.is_empty() {
                list.push((name, left));
            }
        }
        all
    }
}

/// The file with the morphs, which move an outfit in the game.
fn tri(shapes: &[(&str, Moved)]) -> Vec<u8> {
    let mut file = b"PIRT".to_vec();
    let text = |file: &mut Vec<u8>, text: &[u8]| {
        file.push(text.len() as u8);
        file.extend(text);
    };
    for on_texture in [false, true] {
        let all = shapes.iter().map(|(name, all)| {
            (
                name,
                if on_texture {
                    &all.on_texture
                } else {
                    &all.points
                },
            )
        });
        let all: Vec<_> = all.filter(|(_, all)| !all.is_empty()).collect();
        file.extend((all.len() as u16).to_le_bytes());
        for (name, morphs) in all {
            text(&mut file, name.as_bytes());
            file.extend((morphs.len() as u16).to_le_bytes());
            for (name, points) in morphs {
                text(&mut file, name.as_bytes());
                let numbers = points.iter().flat_map(|(_, far)| far);
                let step = numbers.fold(0_f32, |all, own| all.max(own.abs())) / 32767.;
                file.extend(step.to_le_bytes());
                file.extend((points.len() as u16).to_le_bytes());
                for (at, far) in points {
                    file.extend(at.to_le_bytes());
                    let far = &far[..if on_texture { 2 } else { 3 }];
                    let steps = far.iter().map(|own| (own / step) as i16);
                    file.extend(steps.flat_map(i16::to_le_bytes));
                }
            }
        }
    }
    file
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::env;

    #[test]
    fn a_broken_mesh_never_stops_it() {
        let folder = env::temp_dir().join(format!("atrium-made-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        let robe = include_bytes!("../tests/made/robe.nif");
        for (name, own) in [
            (
                "SliderSets/robe.osp",
                &include_bytes!("../tests/made/robe.osp")[..],
            ),
            (
                "ShapeData/x/robe.osd",
                include_bytes!("../tests/made/robe.osd"),
            ),
        ] {
            let file = folder.join(name);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, own).unwrap();
        }
        let project = Project::read(&folder).unwrap();
        let set = &project.sets[0];
        let change = Change::of(&project, set).unwrap();
        fs::remove_dir_all(&folder).unwrap();
        // All of its points are cut off, so the shape goes too.
        let values = [("No Pouch".to_owned(), [Some(1.); 2])].into();
        let make = |mesh: &[u8]| files(mesh, set, &change, &values, "robe.tri".into());
        assert_eq!(make(robe).unwrap().len(), 3);
        for at in 0..robe.len() {
            make(&robe[..at]);
            let mut broken = robe.to_vec();
            broken[at] = [0, 1, 0x7f, 0xff][at % 4];
            make(&broken);
        }
    }

    #[test]
    fn numbers_get_shorter_as_in_the_game() {
        // From here on, they are not finite.
        for number in 0..0x7c00 {
            for number in [number, 0x8000 | number] {
                assert_eq!(to_half(from_half(number)), number);
            }
        }
        let all = [f32::INFINITY, 1e9, -65_520., 65_519., 1e-9, 1.000_488_3];
        assert_eq!(
            all.map(to_half),
            [0x7c00, 0x7c00, 0xfc00, 0x7bff, 0, 0x3c00]
        );
    }
}
