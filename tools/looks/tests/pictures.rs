//! Draws made-up tattoos, and looks at the pictures.
#[allow(dead_code)]
#[path = "setup/mesh.rs"]
mod mesh;
mod setup;

use flate2::Crc;
use flate2::read::ZlibDecoder;
use mesh::archive;
use serde_json::Value;
use setup::Setup;
use std::fs;
use std::io::Read;
use std::process::Command;

const RED: [u8; 4] = [255, 0, 0, 255];
const GROUND: [u8; 4] = [146, 128, 114, 255];

/// A texture with one rectangle in this colour, from its left upper corner on.
fn texture(side: usize, at: [usize; 2], size: [usize; 2], colour: [u8; 4]) -> Vec<u8> {
    let mut file = vec![0; 128];
    file[..4].copy_from_slice(b"DDS ");
    let mut set = |at: usize, value: u32| file[at..at + 4].copy_from_slice(&value.to_le_bytes());
    for (at, value) in [(12, side as u32), (16, side as u32), (28, 1), (88, 32)] {
        set(at, value);
    }
    for i in 0..4 {
        set(92 + 4 * i, 0xFF << (8 * i));
    }
    for i in 0..side * side {
        let inside = [i % side, i / side].into_iter().zip(at).zip(size);
        let mut inside = inside.map(|((i, at), size)| (at..at + size).contains(&i));
        let is_inside = inside.all(|inside| inside);
        file.extend(if is_inside { colour } else { [0; 4] });
    }
    file
}

impl Setup {
    fn texture(&self, path: &str, bytes: &[u8]) {
        self.write(&path.replace('\\', "/"), bytes);
    }

    fn pictures(&self, textures: &[&str]) -> Vec<Value> {
        fs::write(self.0.0.join("list.txt"), textures.join("\n")).unwrap();
        let mut program = Command::new(env!("CARGO_BIN_EXE_atrium-looks"));
        program.arg("picture").arg(self.0.data());
        let output = program.args([self.0.0.join("list.txt"), self.0.0.join("pictures")]);
        let output = output.output().unwrap();
        assert!(output.status.success(), "{output:?}");
        serde_json::from_slice(&output.stdout).unwrap()
    }

    /// Its pixels, 256 in each row.
    fn pixels(&self, picture: &Value) -> Vec<[u8; 4]> {
        let name = picture["file"].as_str().expect("it has a picture");
        let png = fs::read(self.0.0.join("pictures").join(name)).unwrap();
        let mut left = &png[8..];
        let mut rows = Vec::new();
        while let Some((length, rest)) = left.split_first_chunk() {
            let (part, rest) = rest.split_at(4 + u32::from_be_bytes(*length) as usize);
            let (sum, rest) = rest.split_first_chunk().unwrap();
            let mut expected = Crc::new();
            expected.update(part);
            assert_eq!(u32::from_be_bytes(*sum), expected.sum());
            if let Some(packed) = part.strip_prefix(b"IDAT") {
                ZlibDecoder::new(packed).read_to_end(&mut rows).unwrap();
            }
            left = rest;
        }
        assert_eq!(rows.len(), 256 * (256 * 4 + 1));
        let pixels = rows.chunks(256 * 4 + 1).flat_map(|row| {
            assert_eq!(row[0], 0);
            row[1..].chunks(4).map(|four| four.try_into().unwrap())
        });
        pixels.collect()
    }
}

#[test]
fn a_picture_shows_only_the_part_with_something_on_it() {
    let setup = Setup::new("a_picture_shows", &[]);
    let path = "textures\\pack\\bar.dds";
    setup.texture(path, &texture(512, [100, 300], [40, 20], RED));
    let picture = &setup.pictures(&[path])[0];
    assert_eq!(picture["texture"], path);
    let pixels = setup.pixels(picture);
    let at = |x: usize, y: usize| pixels[y * 256 + x];
    // Twice as wide as high, in the middle, with a little room around it.
    assert_eq!([at(128, 128), at(20, 128), at(235, 128)], [RED; 3]);
    assert_eq!([at(128, 80), at(128, 176)], [RED; 2]);
    let around = [
        at(3, 128),
        at(252, 128),
        at(128, 55),
        at(128, 200),
        at(0, 0),
    ];
    assert_eq!(around, [GROUND; 5]);

    // Half of it can be seen through, and it fills the whole texture.
    setup.texture(path, &texture(8, [0, 0], [8, 8], [255, 255, 255, 128]));
    let pixels = setup.pixels(&setup.pictures(&[path])[0]);
    assert_eq!(pixels[128 * 256 + 128], [201, 192, 185, 255]);
}

/// The same bar at each of these places.
fn bars(places: &[[usize; 2]]) -> Vec<u8> {
    let mut all = texture(256, [0, 0], [0, 0], RED);
    for at in places {
        let one = texture(256, *at, [20, 4], RED);
        all.iter_mut().zip(one).for_each(|(all, one)| *all |= one);
    }
    all
}

#[test]
fn of_the_same_on_both_arms_a_picture_shows_one() {
    let setup = Setup::new("of_the_same_on_both_arms", &[]);
    let red = |places: &[[usize; 2]]| {
        let path = format!("textures\\bars{places:?}.dds");
        setup.texture(&path, &bars(places));
        let pixels = setup.pixels(&setup.pictures(&[&path])[0]);
        pixels.iter().filter(|pixel| pixel[1] < 20).count()
    };
    // One as wide as the picture.
    assert!(red(&[[10, 40], [210, 40]]) > 8_000);
    assert!(red(&[[100, 10], [100, 200]]) > 8_000);
    // All three, which are small.
    let three = red(&[[10, 40], [110, 40], [210, 40]]);
    assert!((1..2_000).contains(&three), "{three}");
}

#[test]
fn a_picture_is_drawn_again_only_if_its_texture_is_new() {
    let setup = Setup::new("a_picture_is_drawn_again", &[]);
    let path = "textures\\pack\\bar.dds";
    setup.texture(path, &texture(8, [2, 2], [4, 4], RED));
    // The same one twice.
    let first = setup.pictures(&[path, path]);
    assert_eq!(first[0], first[1]);
    let file = setup
        .0
        .0
        .join("pictures")
        .join(first[0]["file"].as_str().unwrap());
    fs::write(&file, b"mark").unwrap();
    assert_eq!(setup.pictures(&[path])[0], first[0]);
    assert_eq!(fs::read(&file).unwrap(), b"mark");
    setup.texture(path, &texture(16, [2, 2], [4, 4], RED));
    let next = &setup.pictures(&[path])[0];
    assert_ne!(next["file"], first[0]["file"]);
    setup.pixels(next);
    let all = fs::read_dir(setup.0.0.join("pictures")).unwrap();
    assert_eq!(all.count(), 2);
}

#[test]
fn without_a_picture_it_says_why() {
    let setup = Setup::new("without_a_picture", &[]);
    let good = texture(8, [2, 2], [4, 4], RED);
    for (file, bytes) in [
        ("child\\star", &good),
        ("pack\\nude", &good),
        ("pack\\clear", &texture(8, [0, 0], [0, 0], RED)),
        ("pack\\damaged", &good[..200].to_vec()),
        ("pack\\both", &good),
    ] {
        setup.texture(&format!("textures\\{file}.dds"), bytes);
    }
    let blue = texture(8, [2, 2], [4, 4], [0, 0, 255, 255]);
    let files = [
        ("textures\\pack\\packed.dds", blue.clone()),
        ("textures\\pack\\both.dds", blue),
        ("textures\\pack\\torn.dds", b"DDS ".to_vec()),
    ];
    let files = files.map(|(name, content)| (name, content));
    setup.write("Pack.bsa", &archive(3, &files));
    // Packed, but not as it says.
    let stuck = [("textures\\pack\\stuck.dds", vec![9; 40])];
    setup.write("Stuck.bsa", &archive(7, &stuck));
    let names = [
        "child\\star",
        "pack\\nude",
        "pack\\clear",
        "pack\\damaged",
        "pack\\nowhere",
        "pack\\torn",
        "pack\\stuck",
        "pack\\packed",
        "pack\\both",
    ];
    let paths = names.map(|name| format!("textures\\{name}.dds"));
    let all = setup.pictures(&paths.each_ref().map(|path| &**path));
    let whys: Vec<_> = all.iter().filter_map(|one| one["why"].as_str()).collect();
    let unreadable = "is a texture that this cannot read";
    let expected = [
        "is for children",
        "has nothing to see",
        unreadable,
        "is not there",
        unreadable,
        unreadable,
    ];
    assert_eq!(whys, expected);
    let middle = |at: usize| setup.pixels(&all[at])[128 * 256 + 128];
    assert_eq!([middle(7), middle(8)], [[0, 0, 255, 255], RED]);
    // The drawing alone, so what is private has one too.
    assert_eq!(middle(1), RED);
}
