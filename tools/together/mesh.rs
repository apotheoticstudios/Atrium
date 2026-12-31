//! Makes the meshes of the made-up world. Each line of the input is `<file>`, a tab, and its plates,
//! `<x0>,<x1>,<z0>,<z1>;<...>`.
#[path = "../clothing/tests/made_nif/mod.rs"]
mod made_nif;
use made_nif::{COAT, Plate, nif};

fn plate(text: &str) -> Plate<'_> {
    let at: Vec<f32> = text.split(',').map(|n| n.parse().unwrap()).collect();
    Plate {
        x: [at[0], at[1]],
        z: [at[2], at[3]],
        ..COAT
    }
}

fn main() {
    for line in std::io::stdin().lines().map(Result::unwrap) {
        let (file, plates) = line.split_once('\t').unwrap();
        let plates: Vec<Plate<'_>> = plates.split(';').map(plate).collect();
        std::fs::write(file, nif(&plates)).unwrap();
    }
}
