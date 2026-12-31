//! One colour for each skin, so that a window can show at a glance if it is light or dark.
use crate::files::Files;
use crate::rules::in_parallel;
use crate::skins::Skin;
use shared::texture::Texture;
use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::Cursor;
use std::path::PathBuf;

/// How many places of a texture count on each side.
const SIDE: usize = 32;
/// The same as in `clothing/src/draw.rs`: the game has strong lights, so its textures are dark.
const LIFT: f32 = 0.5;

/// Like `#e2b59e`, in the order of the skins. `None` if there is no texture that this can read.
pub fn of_skins(files: &Files, skins: &[Skin]) -> Vec<Option<String>> {
    let shown = skins.iter().map(Skin::shown);
    // A mix has the same textures as its packs.
    let all: BTreeSet<_> = shown.clone().flatten().collect();
    let all: Vec<_> = all.into_iter().collect();
    let colours = in_parallel(&all, |(path, copy)| {
        Some(middle(&read(files, path, *copy)?))
    });
    let colours: BTreeMap<_, _> = all.into_iter().zip(colours).collect();
    shown.map(|shown| colours[&shown?].clone()).collect()
}

fn read(files: &Files, path: &str, copy: Option<&PathBuf>) -> Option<Texture> {
    if let Some(file) = copy.cloned().or_else(|| files.data.find(path)) {
        return Texture::read(&mut File::open(file).ok()?, SIDE);
    }
    let mut texture = None;
    let packed = BTreeSet::from([path.to_owned()]);
    let read = files.read_all(&packed, |_, bytes| {
        texture = Texture::read(&mut Cursor::new(bytes), SIDE);
    });
    read.ok().and(texture)
}

/// Half of the texture is darker and half is lighter, so eyes, lips and dark edges hardly count.
fn middle(texture: &Texture) -> String {
    let place = |at: usize| (at as f32 + 0.5) / SIDE as f32;
    let places = (0..SIDE * SIDE).map(|at| [place(at % SIDE), place(at / SIDE)]);
    let colours: Vec<_> = places.map(|place| texture.at(place)).collect();
    let middle = [0, 1, 2].map(|channel| {
        let mut all: Vec<_> = colours.iter().map(|colour| colour[channel]).collect();
        *all.select_nth_unstable(SIDE * SIDE / 2).1
    });
    // All three by the same, or red would become pink.
    let most = f32::from(middle.into_iter().fold(1, u8::max)) / 255.;
    let lift = most.powf(LIFT - 1.);
    let [red, green, blue] = middle.map(|part| (f32::from(part) * lift).round() as u8);
    format!("#{red:02x}{green:02x}{blue:02x}")
}
