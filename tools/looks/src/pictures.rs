//! Small flat pictures of paints and tattoos, for a window that lets people choose. Only the texture
//! itself is drawn, and never a body.
use crate::files::{Files, Place, below};
use crate::rules::in_parallel;
use atrium_plugins::{Data, childish};
use flate2::write::ZlibEncoder;
use flate2::{Compression, Crc};
use serde::Serialize;
use shared::bodies::is_for_children;
use shared::texture::Texture;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs::File;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{self, Cursor, Write};
use std::path::Path;
use std::{fs, process};

/// Part of each name, so that a new way of drawing makes new files.
const WAY: &str = "paints 1";
const SIDE: usize = 256;
/// How many places of a texture count on each side. A tattoo is often only a small part of it.
const FINE: usize = 1024;
/// What the game does not show either.
const CLEAR: u8 = 12;
/// On each side, to find drawings that are far from each other.
const FIELDS: usize = 32;
/// White and black tattoos can both be seen on it.
const GROUND: [f32; 3] = [146., 128., 114.];
/// No pictures of these.
const PRIVATE: [&str; 13] = [
    "nude", "naked", "nipple", "areola", "pubic", "genital", "erotic", "sexy", "slut", "whore",
    "fetish", "bondage", "porn",
];

#[derive(Serialize)]
pub struct Picture<'a> {
    texture: &'a str,
    /// Its name in the output folder.
    #[serde(skip_serializing_if = "Option::is_none")]
    file: Option<String>,
    /// Why there is none.
    #[serde(skip_serializing_if = "Option::is_none")]
    why: Option<&'static str>,
}

pub fn is_private(text: &str) -> bool {
    let text = text.to_lowercase();
    PRIVATE.iter().any(|word| text.contains(word))
}

/// `textures` are paths in Data, as `choices` names them.
pub fn pictures<'a>(
    data: &Data,
    textures: &[&'a str],
    output: &Path,
) -> io::Result<Vec<Picture<'a>>> {
    fs::create_dir_all(output)?;
    let paths: Vec<_> = textures
        .iter()
        .map(|text| below("textures", text))
        .collect();
    let is_loose = |path: &String| data.find(path).is_some();
    // Reading the lists of all archives takes the longest, and most paints are in none.
    let files = match paths.iter().all(is_loose) {
        true => None,
        false => Some(Files::read(data)?),
    };
    // Two paints can have the same texture.
    let (mut loose, mut packed) = (BTreeMap::new(), BTreeMap::new());
    let mut all: Vec<Result<String, &str>> = Vec::new();
    for path in &paths {
        let from = data.find(path);
        let home = || match files.as_ref()?.place(path) {
            Place::Archive => files.as_ref()?.home(path).and_then(|name| data.find(&name)),
            _ => None,
        };
        let named = match from.clone().or_else(home) {
            _ if childish(path) || is_for_children(path) => Err("is for children"),
            _ if is_private(path) => Err("is private"),
            None => Err("is not there"),
            Some(file) => match stamp(path, &file) {
                Ok(stamp) => Ok(format!("{stamp:016x}.png")),
                Err(_) => Err(UNREADABLE),
            },
        };
        if let Ok(name) = &named
            && !output.join(name).exists()
        {
            match from {
                Some(file) => _ = loose.insert(name.clone(), file),
                None => _ = packed.insert(path.clone(), name.clone()),
            }
        }
        all.push(named);
    }
    let loose: Vec<_> = loose.into_iter().collect();
    let mut made = in_parallel(&loose, |(name, file)| {
        // One that another program keeps for itself does not cost the others.
        let file = File::open(file).ok();
        let texture = file.and_then(|mut file| Texture::read(&mut file, FINE));
        Ok((name.clone(), save(texture, &output.join(name))?))
    });
    if let Some(files) = &files {
        let paths: BTreeSet<_> = packed.keys().cloned().collect();
        files.read_all(&paths, |path, bytes| {
            let texture = Texture::read(&mut Cursor::new(bytes), FINE);
            let name = &packed[path];
            let why = save(texture, &output.join(name));
            made.push(why.map(|why| (name.clone(), why)));
        })?;
    }
    let made: HashMap<_, _> = made.into_iter().collect::<io::Result<_>>()?;
    let picture = |(texture, named): (&&'a str, Result<String, &'static str>)| {
        let named = named.and_then(|name| {
            match made.get(&name) {
                Some(Some(why)) => Err(*why),
                // One in an archive that could not be read.
                None if !output.join(&name).exists() => Err(UNREADABLE),
                _ => Ok(name),
            }
        });
        Picture {
            texture,
            why: named.as_ref().err().copied(),
            file: named.ok(),
        }
    };
    Ok(textures.iter().zip(all).map(picture).collect())
}

const UNREADABLE: &str = "is a texture that this cannot read";

/// Changes if somebody replaces the file. `file` is the texture, or the archive that has it.
fn stamp(path: &str, file: &Path) -> io::Result<u64> {
    let about = fs::metadata(file)?;
    let mut all = DefaultHasher::new();
    (WAY, path, about.len(), about.modified().ok()).hash(&mut all);
    Ok(all.finish())
}

/// Why there is no picture, if there is none.
fn save(texture: Option<Texture>, path: &Path) -> io::Result<Option<&'static str>> {
    let Some(texture) = texture else {
        return Ok(Some(UNREADABLE));
    };
    let Some(rows) = draw(&texture) else {
        return Ok(Some("has nothing to see"));
    };
    // Nobody finds half a file under this name.
    let part = path.with_extension(process::id().to_string());
    fs::write(&part, png(&rows)?)?;
    fs::rename(part, path)?;
    Ok(None)
}

/// Which of these fields to show. The same drawing is often on both arms, far from each other, and
/// both in one picture are two specks. So it is one of them, if it is a large part of the whole.
fn main_part(fields: &[u64]) -> Vec<bool> {
    let mut left = fields.to_vec();
    let mut best = (0, Vec::new());
    for start in 0..left.len() {
        let (mut sum, mut part, mut next) = (0, Vec::new(), vec![start]);
        while let Some(at) = next.pop() {
            let here = std::mem::take(&mut left[at]);
            if here == 0 {
                continue;
            }
            sum += here;
            part.push(at);
            let around = |at: usize| at.saturating_sub(1)..(at + 2).min(FIELDS);
            for y in around(at / FIELDS) {
                next.extend(around(at % FIELDS).map(|x| y * FIELDS + x));
            }
        }
        if sum > best.0 {
            best = (sum, part);
        }
    }
    let is_large = best.0 * 5 >= fields.iter().sum::<u64>() * 2;
    let is_shown = |at| !is_large || best.1.contains(&at);
    (0..fields.len()).map(is_shown).collect()
}

/// The rows of a picture of the part that is not clear.
fn draw(texture: &Texture) -> Option<Vec<u8>> {
    let colour = |x: usize, y: usize| texture.at([x, y].map(|at| (at as f32 + 0.5) / FINE as f32));
    let solid = |x: usize, y: usize| Some(colour(x, y)[3]).filter(|solid| *solid > CLEAR);
    let field = |x: usize, y: usize| y * FIELDS / FINE * FIELDS + x * FIELDS / FINE;
    let seen = (0..FINE * FINE).map(|at| (at % FINE, at / FINE));
    let mut fields = vec![0; FIELDS * FIELDS];
    for (x, y) in seen.clone() {
        fields[field(x, y)] += solid(x, y).map_or(0, u64::from);
    }
    let shown = main_part(&fields);
    let seen = seen.filter(|(x, y)| solid(*x, *y).is_some() && shown[field(*x, *y)]);
    let edges = seen.fold(None, |edges, (x, y)| {
        let [left, top, right, bottom] = edges.unwrap_or([x, y, x, y]);
        Some([left.min(x), top.min(y), right.max(x), bottom.max(y)])
    });
    let [left, top, right, bottom] = edges?.map(|at| at as f32);
    let side = (right - left).max(bottom - top) + 1.;
    // With a little room around it.
    let side = side * 1.1;
    let start = [
        (left + right + 1. - side) / 2.,
        (top + bottom + 1. - side) / 2.,
    ];
    // Between the pixels, and more than one of them if the picture is smaller.
    let step = side / SIDE as f32;
    let finer = step.ceil().max(1.) as usize;
    let mix = |x: f32, y: f32| {
        let (x, y) = (x - 0.5, y - 0.5);
        let mut sum = [0.; 4];
        for (dx, dy) in [(0., 0.), (1., 0.), (0., 1.), (1., 1.)] {
            let (at_x, at_y) = (x.floor() + dx, y.floor() + dy);
            if ![at_x, at_y]
                .iter()
                .all(|at| (0. ..FINE as f32).contains(at))
            {
                continue;
            }
            let share = (1. - (x - at_x).abs()) * (1. - (y - at_y).abs());
            let [colours @ .., solid] = colour(at_x as usize, at_y as usize).map(f32::from);
            let solid = solid / 255. * share;
            for (sum, colour) in sum.iter_mut().zip(colours) {
                *sum += colour * solid;
            }
            sum[3] += solid;
        }
        sum
    };
    let mut rows = Vec::with_capacity(SIDE * (SIDE * 4 + 1));
    for row in 0..SIDE {
        // The way in which the row is packed: as it is.
        rows.push(0);
        for column in 0..SIDE {
            let mut sum = [0.; 4];
            for i in 0..finer * finer {
                let at = |pixel: usize, part: usize| {
                    (pixel as f32 + (part as f32 + 0.5) / finer as f32) * step
                };
                let here = mix(
                    start[0] + at(column, i % finer),
                    start[1] + at(row, i / finer),
                );
                sum.iter_mut()
                    .zip(here)
                    .for_each(|(sum, here)| *sum += here);
            }
            let [colours @ .., solid] = sum.map(|part| part / (finer * finer) as f32);
            let mixed = [0, 1, 2].map(|i| colours[i] + GROUND[i] * (1. - solid));
            rows.extend(mixed.map(|part| part.round() as u8));
            rows.push(255);
        }
    }
    Some(rows)
}

/// The file for these rows: eight bits each of red, green, blue and how solid it is.
fn png(rows: &[u8]) -> io::Result<Vec<u8>> {
    let mut packed = ZlibEncoder::new(Vec::new(), Compression::default());
    packed.write_all(rows)?;
    let side = (SIDE as u32).to_be_bytes();
    let head = [&side[..], &side, &[8, 6, 0, 0, 0]].concat();
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    for (kind, data) in [
        (b"IHDR", head),
        (b"IDAT", packed.finish()?),
        (b"IEND", vec![]),
    ] {
        png.extend((data.len() as u32).to_be_bytes());
        let mut sum = Crc::new();
        for part in [&kind[..], &data] {
            png.extend(part);
            sum.update(part);
        }
        png.extend(sum.sum().to_be_bytes());
    }
    Ok(png)
}
