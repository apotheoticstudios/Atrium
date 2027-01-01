//! Runs `picture` on a made-up game.
#[path = "../../plugins/tests/made_up/mod.rs"]
mod made_up;

mod made_nif;

use made_nif::{COAT, Form, Plate, dds, nif, parts, pixels};
use made_up::*;
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::fs;
use std::process::Command;
use std::time::{Duration, UNIX_EPOCH};

const NORD: u32 = 0x13746;
const CHILD: u32 = 0x2C65B;
const COAT_M: &str = "clothes\\coat\\m\\coat_1.nif";
const COAT_F: &str = "Clothes\\Coat\\F\\Coat_1.nif";

/// A piece and its meshes, with the name and the places.
fn piece(world: Made, id: u32, name: &str, slots: u32, race: u32, meshes: [&str; 2]) -> Made {
    let [men, women] = meshes;
    let fields = [link("RNAM", race), text("MOD2", men), text("MOD3", women)];
    let world = world.record("ARMA", id + 0x100, "", &fields);
    let fields = [
        text("FULL", name),
        link("BOD2", slots),
        link("MODL", id + 0x100),
    ];
    world.record("ARMO", id, &name.replace(' ', ""), &fields)
}

fn outfit(world: Made, id: u32, name: &str, pieces: &[u32]) -> Made {
    let pieces: Vec<_> = pieces.iter().flat_map(|id| id.to_le_bytes()).collect();
    world.record("OTFT", id, name, &[field("INAM", &pieces)])
}

fn world() -> Folder {
    let world = Made::new(MASTER, &[])
        .race(NORD, "NordRace", false)
        .race(CHILD, "SmallRace", true)
        .npc(0x900, "Bob", NORD, &[])
        .npc(0x901, "Tim", CHILD, &[]);
    let world = piece(world, 0x801, "Coat", 0x4, NORD, [COAT_M, COAT_F]);
    let world = piece(world, 0x802, "Boots", 0x80, NORD, ["boots.nif", ""]);
    let world = piece(world, 0x803, "Dress", 0x4, NORD, ["", "dress.nif"]);
    let world = piece(world, 0x804, "Silk Bikini", 0x4, NORD, ["silk.nif", ""]);
    let world = piece(world, 0x805, "Ribbon", 1 << 22, NORD, ["silk.nif", ""]);
    let world = piece(world, 0x806, "Small Coat", 0x4, CHILD, [COAT_M, ""]);
    let world = piece(world, 0x807, "Coat for Children", 0x4, NORD, [COAT_M, ""]);
    let world = piece(world, 0x808, "Hat", 0x1, NORD, ["Toys\\Dildo\\hat.nif", ""]);
    let world = piece(world, 0x809, "Cape", 0x4, NORD, ["cape.nif", ""]);
    let world = piece(world, 0x80A, "Second Coat", 0x4, NORD, ["dress.nif", ""]);
    let world = piece(world, 0x80D, "Nipple Rings", 0x4, NORD, ["silk.nif", ""]);
    // One name of a piece is enough, whether people see it or not.
    let more = |id: &str, name: &str| {
        [
            text("EDID", id),
            text("FULL", name),
            link("BOD2", 0x4),
            link("MODL", 0x904),
        ]
    };
    let world = world
        .flagged("ARMO", 0x80B, 0, &more("SilkTop", "Silk Pasties"))
        .flagged("ARMO", 0x80C, 0, &more("ChastityTop", "Silk Top"));
    // A part of a body for some scene. Real clothes have a name.
    let fields = [
        text("EDID", "AnyPart"),
        link("BOD2", 1 << 22),
        link("MODL", 0x904),
    ];
    let world = world.flagged("ARMO", 0x80E, 0, &fields);
    let world = outfit(world, 0x810, "All", &[0x801, 0x802]);
    let world = outfit(world, 0x811, "WithRibbon", &[0x801, 0x805]);
    let world = outfit(world, 0x812, "Toys", &[0x80D, 0x80E]);
    let world = outfit(world, 0x813, "ChildClothes", &[0x801]);
    let world = outfit(world, 0x814, "NakedSuit", &[0x801]);
    let world = outfit(world, 0x815, "TwoCoats", &[0x801, 0x80A]);
    let world = outfit(world, 0x816, "Empty", &[]);
    let folder = Folder::new(&format!("pictures-{:?}", std::thread::current().id()));
    folder.plugins(&[("Skyrim.esm", world.bytes())]);
    mesh(&folder, COAT_M, &nif(&[COAT]));
    mesh(
        &folder,
        COAT_F,
        &nif(&[Plate {
            x: [-10., 10.],
            ..COAT
        }]),
    );
    mesh(&folder, "boots.nif", &nif(&[BOOTS]));
    let half = Plate {
        x: [0., 40.],
        ..COAT
    };
    mesh(&folder, "dress.nif", &nif(&[half]));
    folder
}

const BOOTS: Plate = Plate {
    name: "Boots",
    z: [0., 20.],
    form: Form::Old,
    ..COAT
};

fn mesh(folder: &Folder, mesh: &str, bytes: &[u8]) {
    let path = mesh.to_lowercase().replace('\\', "/");
    let path = folder.data().join("meshes").join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}

fn run(folder: &Folder, more: &[&str], things: &[&str]) -> Result<Vec<Value>, String> {
    let mut program = Command::new(env!("CARGO_BIN_EXE_atrium-clothing"));
    program.arg("picture").arg(folder.data()).arg(folder.list());
    let output = program
        .args(more)
        .args(things)
        .arg(folder.0.join("out"))
        .output();
    let output = output.unwrap();
    if output.status.success() {
        Ok(serde_json::from_slice(&output.stdout).unwrap())
    } else {
        Err(String::from_utf8(output.stderr).unwrap())
    }
}

/// The answer for one thing.
fn one(folder: &Folder, thing: &str) -> Value {
    run(folder, &[], &[thing]).unwrap().remove(0)
}

/// A picture by rows: red, green, blue and how solid it is.
fn picture(folder: &Folder, name: &Value) -> Vec<Vec<[u8; 4]>> {
    let name = name.as_str().unwrap();
    pixels(&fs::read(folder.0.join("out").join(name)).unwrap())
}

fn solid(folder: &Folder, name: &Value) -> Vec<Vec<u8>> {
    let rows = picture(folder, name).into_iter();
    rows.map(|row| row.iter().map(|pixel| pixel[3]).collect())
        .collect()
}

/// The first and the last column, and the first and the last row, with something in them.
fn frame(solid: &[Vec<u8>]) -> [usize; 4] {
    let is_drawn = |row: usize, column: usize| solid[row][column] > 127;
    let rows: Vec<_> = (0..256)
        .filter(|row| (0..256).any(|c| is_drawn(*row, c)))
        .collect();
    let columns: Vec<_> = (0..256)
        .filter(|c| (0..256).any(|row| is_drawn(row, *c)))
        .collect();
    [
        columns[0],
        *columns.last().unwrap(),
        rows[0],
        *rows.last().unwrap(),
    ]
}

#[test]
fn draws_clothes_for_men_and_for_women() {
    let folder = world();
    let coat = one(&folder, "0x801~Skyrim.esm");
    assert_eq!(coat["id"], "0x801~Skyrim.esm");
    assert_eq!(coat.get("why"), None);
    let [left, right, top, bottom] = frame(&solid(&folder, &coat["men"]));
    // As high as there is room, in the middle, and turned a little.
    assert_eq!((top, bottom), (8, 247));
    let wide = right - left + 1;
    assert!((105..113).contains(&wide), "{wide}");
    assert_eq!((left + right) / 2, 127);
    let [left, right, ..] = frame(&solid(&folder, &coat["women"]));
    assert!((right - left).abs_diff(wide / 2) < 3);
    // Women get the boots of men, and men have no dress.
    let boots = one(&folder, "0x802~Skyrim.esm");
    assert!(boots["men"].is_string());
    assert_eq!(boots["men"], boots["women"]);
    let dress = one(&folder, "0x803~Skyrim.esm");
    assert!(dress["women"].is_string());
    let why = "has no mesh for men";
    assert_eq!((dress.get("men"), &dress["why"]), (None, &json!(why)));
}

/// Who wears it looks at us, so what they have on their left is on our right. A mirror would show
/// it the other way round.
#[test]
fn looks_at_the_front() {
    let folder = world();
    let marked = Plate {
        x: [-20., 0.],
        z: [110., 130.],
        ..COAT
    };
    mesh(&folder, COAT_M, &nif(&[COAT, marked]));
    let solid = solid(&folder, &one(&folder, "0x801~Skyrim.esm")["men"]);
    let [first, last, top, _] = frame(&solid);
    let row = &solid[top + 5];
    let middle = usize::midpoint(first, last);
    assert!(row[first..middle - 5].iter().all(|solid| *solid == 0));
    assert!(row[middle + 5..last - 5].iter().all(|solid| *solid == 255));
}

#[test]
fn an_outfit_has_all_its_pieces_but_one_for_each_place() {
    let folder = world();
    let all = one(&folder, "0x810~Skyrim.esm");
    let [.., top, bottom] = frame(&solid(&folder, &all["men"]));
    assert_eq!((top, bottom), (8, 247));
    // Between the coat and the boots there is nothing.
    let rows = solid(&folder, &all["men"]);
    let is_free = |row: &Vec<u8>| row.iter().all(|solid| *solid == 0);
    let gap = rows[9..247].iter().filter(|row| is_free(row)).count();
    assert!((20..24).contains(&gap), "{gap}");
    // The same without an outfit, as for one that we made.
    let both = one(&folder, "0x801~Skyrim.esm|0x802~Skyrim.esm");
    assert_eq!((&both["men"], &both["women"]), (&all["men"], &all["women"]));
    let gone = one(&folder, "0x801~Skyrim.esm|0x802~Gone.esp");
    assert_eq!(gone["why"], "is not there");
    // The game does not put a second coat over the first one.
    let two = one(&folder, "0x815~Skyrim.esm");
    assert_eq!(two["men"], one(&folder, "0x801~Skyrim.esm")["men"]);
}

#[test]
fn never_shows_a_body() {
    let folder = world();
    let before = fs::read(folder.0.join("out").join(name(&folder))).unwrap();
    let body = Plate {
        // Of another length, or its file looks like the one before in the same second.
        name: "Coat 2",
        shader: 5,
        x: [-60., 60.],
        z: [0., 130.],
        ..COAT
    };
    mesh(&folder, COAT_M, &nif(&[body, COAT]));
    let after = fs::read(folder.0.join("out").join(name(&folder))).unwrap();
    assert_eq!(before, after);
    mesh(&folder, COAT_M, &nif(&[body]));
    let coat = one(&folder, "0x801~Skyrim.esm");
    let why = json!("has nothing to see besides a body");
    assert_eq!((coat.get("men"), &coat["why"]), (None, &why));
}

/// Of the coat for men.
fn name(folder: &Folder) -> String {
    let coat = one(folder, "0x801~Skyrim.esm");
    coat["men"].as_str().unwrap().into()
}

#[test]
fn some_clothes_have_no_picture() {
    let folder = world();
    mesh(&folder, "silk.nif", &nif(&[COAT]));
    mesh(&folder, "toys/dildo/hat.nif", &nif(&[COAT]));
    mesh(&folder, "cape.nif", b"Gamebryo");
    mesh(&folder, "dress.nif", b"Gamebryo");
    let nothing = "is no clothing";
    let expected = [
        ("0x80D~Skyrim.esm", nothing),
        ("0x80E~Skyrim.esm", nothing),
        ("0x80B~Skyrim.esm", nothing),
        ("0x80C~Skyrim.esm", nothing),
        ("0x808~Skyrim.esm", nothing),
        ("0x812~Skyrim.esm", nothing),
        ("0x814~Skyrim.esm", nothing),
        ("0x807~Skyrim.esm", "is for children"),
        ("0x813~Skyrim.esm", "is for children"),
        // Its mesh is only for a race of children.
        ("0x806~Skyrim.esm", "has no mesh for adults"),
        ("0x809~Skyrim.esm", "has a mesh that this cannot read"),
        // That it is only for women is not what is wrong with it.
        ("0x803~Skyrim.esm", "has a mesh that this cannot read"),
        ("0x816~Skyrim.esm", "is empty"),
        ("0x900~Skyrim.esm", "is not there"),
        ("0x801~Gone.esp", "is not there"),
    ];
    let things = expected.map(|(id, _)| id);
    let given = run(&folder, &[], &things).unwrap();
    let expected = expected.map(|(id, why)| json!({"id": id, "why": why}));
    assert_eq!(given, expected);
    assert_eq!(fs::read_dir(folder.0.join("out")).unwrap().count(), 0);
    fs::remove_file(folder.data().join("meshes/silk.nif")).unwrap();
    mesh(&folder, "cape.nif", &nif(&[COAT]));
    assert!(one(&folder, "0x809~Skyrim.esm")["men"].is_string());
    fs::remove_file(folder.data().join("meshes/cape.nif")).unwrap();
    assert_eq!(
        one(&folder, "0x809~Skyrim.esm")["why"],
        "has a mesh that is not there"
    );
}

/// Light armour that protects.
fn armor(world: Made, id: u32, name: &str, slots: u32, mesh: &str) -> Made {
    let fields = [link("RNAM", NORD), text("MOD2", mesh)];
    let world = world.record("ARMA", id + 0x100, "", &fields);
    let worn = [slots.to_le_bytes(), 0u32.to_le_bytes()].concat();
    let fields = [
        text("FULL", name),
        field("BOD2", &worn),
        field("DNAM", &2000u32.to_le_bytes()),
        link("MODL", id + 0x100),
    ];
    world.record("ARMO", id, &name.replace(' ', ""), &fields)
}

/// What is in the mesh decides, and not one word of a name. Nobody is in it in any case.
#[test]
fn armour_in_the_form_of_a_bikini_has_a_picture_without_a_body() {
    let world = Made::new(MASTER, &[])
        .race(NORD, "NordRace", false)
        .npc(0x900, "Bob", NORD, &[]);
    let world = armor(world, 0x801, "Ebony Bikini", 0x4, "bikini\\ebony.nif");
    let world = armor(world, 0x802, "Ebony Bikini Gorget", 0x20, "gorget.nif");
    let world = armor(world, 0x803, "Ebony Bikini Thong", 0x4, "gorget.nif");
    let world = armor(world, 0x804, "Ebony Boots", 0x80, "boots.nif");
    let world = armor(world, 0x805, "Ebony Gloves", 0x8, "gone.nif");
    let world = armor(world, 0x806, "Ebony Helmet", 0x1, "broken.nif");
    let world = armor(world, 0x807, "Ebony Belt", 1 << 19, "belt.nif");
    let world = outfit(world, 0x810, "Look", &[0x801, 0x804]);
    let world = outfit(world, 0x811, "LookWithMore", &[0x801, 0x804, 0x805, 0x806]);
    let world = outfit(world, 0x812, "Less", &[0x803, 0x804]);
    let world = outfit(world, 0x813, "Everything", &[0x803, 0x802, 0x804, 0x807]);
    let folder = Folder::new("pictures-bikini");
    folder.plugins(&[("Skyrim.esm", world.bytes())]);
    let top = Plate {
        name: "Ebony Top",
        z: [80., 110.],
        ..COAT
    };
    let of = |thing: &str| one(&folder, &format!("{thing}~Skyrim.esm"));
    mesh(&folder, "bikini/ebony.nif", &nif(&[top]));
    mesh(&folder, "broken.nif", b"Gamebryo");
    for name in ["gorget.nif", "boots.nif", "belt.nif"] {
        mesh(&folder, name, &nif(&[BOOTS]));
    }
    let drawn = picture(&folder, &of("0x801")["men"]);
    // Skin stays out, and so does everything that is called like a part of a body.
    let skin = Plate {
        name: "Any",
        shader: 5,
        z: [0., 130.],
        ..COAT
    };
    let body = Plate {
        name: "Body",
        textures: &["textures\\armor\\ebony.dds"],
        shader: 0,
        ..skin
    };
    mesh(&folder, "bikini/ebony.nif", &nif(&[skin, top, body]));
    assert!(picture(&folder, &of("0x801")["men"]) == drawn);
    mesh(&folder, "bikini/ebony.nif", &nif(&[skin, body]));
    assert_eq!(of("0x801")["why"], "has nothing to see besides a body");
    mesh(&folder, "bikini/ebony.nif", &nif(&[top]));
    // A piece without a mesh, or with one that is damaged, does not take the picture away.
    let look = picture(&folder, &of("0x810")["men"]);
    assert!(picture(&folder, &of("0x811")["men"]) == look);
    assert_eq!(of("0x805")["why"], "has a mesh that is not there");
    assert_eq!(of("0x806")["why"], "has a mesh that this cannot read");
    for thing in ["0x803", "0x812", "0x813"] {
        assert!(of(thing)["men"].is_string(), "{thing}");
    }
    // By the path of a mesh, as the outfit builder asks.
    mesh(&folder, "bikini/silk.nif", &nif(&[skin, top, body]));
    let silk = one(&folder, "meshes\\bikini\\silk");
    assert!(picture(&folder, &silk["men"]) == drawn);
}

/// All clothes have a picture, also those for the night, for swimming and for below clothes. It is
/// the empty garment in any case, and a mesh with nothing else than skin has none.
#[test]
fn underwear_has_a_picture_without_a_body() {
    let mut world = Made::new(MASTER, &[])
        .race(NORD, "NordRace", false)
        .race(CHILD, "SmallRace", true)
        .npc(0x900, "Bob", NORD, &[]);
    let names = [
        ("Silk Panty", 1 << 22),
        ("Lace Lingerie", 0x4),
        ("Swimsuit", 0x4),
        ("Nightgown", 0x4),
        ("Sheer Dress (Lewd)", 0x4),
    ];
    for (id, (name, slots)) in (0x801..).zip(names) {
        world = piece(world, id, name, slots, NORD, ["silk.nif", ""]);
    }
    let world = piece(
        world,
        0x806,
        "Swimsuit for Kids",
        0x4,
        NORD,
        ["silk.nif", ""],
    );
    let world = piece(world, 0x807, "Small Swimsuit", 0x4, CHILD, ["silk.nif", ""]);
    let world = piece(world, 0x808, "Boots", 0x80, NORD, ["boots.nif", ""]);
    let world = outfit(world, 0x810, "Look", &[0x801, 0x808]);
    let folder = Folder::new("pictures-underwear");
    folder.plugins(&[("Skyrim.esm", world.bytes())]);
    let of = |id: &str| one(&folder, &format!("{id}~Skyrim.esm"));
    let silk = Plate {
        name: "Panty",
        textures: &["textures\\clothes\\lingerie\\silk.dds"],
        z: [60., 80.],
        ..COAT
    };
    mesh(&folder, "silk.nif", &nif(&[silk]));
    mesh(&folder, "boots.nif", &nif(&[BOOTS]));
    let drawn = picture(&folder, &of("0x801")["men"]);
    let look = picture(&folder, &of("0x810")["men"]);
    assert!(look != drawn);
    let skin = Plate {
        name: "Any",
        textures: &["textures\\actors\\character\\female\\femalebody_1.dds"],
        z: [0., 130.],
        ..COAT
    };
    let layer = Plate {
        name: "Underwear",
        textures: &["textures\\actors\\character\\female\\underwear.dds"],
        ..skin
    };
    let body = Plate {
        name: "Body",
        textures: &["textures\\clothes\\silk.dds"],
        ..skin
    };
    mesh(&folder, "silk.nif", &nif(&[skin, silk, layer, body]));
    for id in ["0x801", "0x802", "0x803", "0x804", "0x805"] {
        assert!(picture(&folder, &of(id)["men"]) == drawn, "{id}");
        let shown = model(&folder, &[], "men", &format!("{id}~Skyrim.esm"));
        assert_eq!(shown["shapes"].as_array().unwrap().len(), 1, "{id}");
    }
    assert!(picture(&folder, &of("0x810")["men"]) == look);
    assert_eq!(of("0x806")["why"], "is for children");
    assert_eq!(of("0x807")["why"], "has no mesh for adults");
    mesh(&folder, "silk.nif", &nif(&[skin, layer, body]));
    assert_eq!(of("0x801")["why"], "has nothing to see besides a body");
}

#[test]
fn the_name_says_what_it_was_made_from() {
    let folder = world();
    let first = name(&folder);
    // What is there is not drawn again.
    let path = folder.0.join("out").join(&first);
    let mut kept = fs::read(&path).unwrap();
    kept.extend(b"kept");
    fs::write(&path, &kept).unwrap();
    assert_eq!(name(&folder), first);
    assert!(fs::read(&path).unwrap() == kept);
    let coat = folder.data().join("meshes/clothes/coat/m/coat_1.nif");
    let coat = |time| {
        let file = fs::File::options().write(true).open(&coat).unwrap();
        file.set_modified(UNIX_EPOCH + Duration::from_secs(time))
            .unwrap();
        name(&folder)
    };
    let small = coat(1_000_000);
    // If this changes, everybody's pictures are drawn again. Then change `WAY` too.
    assert_eq!(small, "252d5f3de86eed78.png");
    mesh(&folder, COAT_M, &nif(&[COAT, BOOTS]));
    let large = coat(1_000_000);
    let names = BTreeSet::from([&first, &small, &large, &coat(2_000_000)].map(String::from));
    assert_eq!(names.len(), 4);
    // Nothing is left over from writing.
    let files = fs::read_dir(folder.0.join("out")).unwrap();
    let files: BTreeSet<_> = files.map(|file| file.unwrap().file_name()).collect();
    assert!(
        files
            .iter()
            .all(|file| file.to_string_lossy().ends_with(".png"))
    );
}

#[test]
fn finds_meshes_in_archives_and_before_they_are_deployed() {
    let folder = world();
    let loose = name(&folder);
    let loose = fs::read(folder.0.join("out").join(loose)).unwrap();
    let boots = nif(&[BOOTS]);
    let wide = nif(&[Plate {
        x: [-40., 40.],
        ..COAT
    }]);
    let pack = |mesh: &[u8]| {
        let folder = "meshes\\clothes\\coat\\m";
        archive(105, 0x3, &[(folder, &[("coat_1.nif", 0, mesh)])])
    };
    fs::write(folder.data().join("Skyrim - Meshes0.bsa"), pack(&boots)).unwrap();
    // A loose file counts before one in an archive.
    let picture = |folder: &Folder| fs::read(folder.0.join("out").join(name(folder))).unwrap();
    assert_eq!(picture(&folder), loose);
    fs::remove_file(
        folder
            .data()
            .join("meshes")
            .join("clothes/coat/m/coat_1.nif"),
    )
    .unwrap();
    let packed = name(&folder);
    let shown = frame(&solid(&folder, &json!(packed)));
    assert!(shown[3] - shown[2] < 200, "{shown:?}");
    // The archive of a later plugin counts before that of the game, whatever it is called.
    let mut list = fs::read_to_string(folder.list()).unwrap();
    list += "*A.esp\r\n";
    fs::write(folder.list(), list).unwrap();
    fs::write(
        folder.data().join("A.esp"),
        Made::new(0, &["Skyrim.esm"]).bytes(),
    )
    .unwrap();
    fs::write(folder.data().join("A.bsa"), pack(&wide)).unwrap();
    let shown = frame(&solid(&folder, &json!(name(&folder))));
    assert!(shown[3] - shown[2] == 239, "{shown:?}");
    assert!(shown[1] - shown[0] > 200, "{shown:?}");
    // One that is not deployed yet counts before all.
    let new = folder.0.join("new.nif");
    fs::write(&new, nif(&[COAT])).unwrap();
    let over = folder.0.join("over.txt");
    let line = format!("Meshes\\Clothes\\Coat\\M\\Coat_1.nif\t{}", new.display());
    fs::write(&over, line).unwrap();
    let more = ["--over", over.to_str().unwrap()];
    let given = run(&folder, &more, &["0x801~Skyrim.esm"]).unwrap();
    let path = folder.0.join("out").join(given[0]["men"].as_str().unwrap());
    assert_eq!(fs::read(path).unwrap(), loose);
}

/// A version of an outfit before BodySlide builds it. What it makes stands before it.
#[test]
fn shows_what_bodyslide_starts_from() {
    let folder = world();
    let sources = "CalienteTools\\BodySlide\\ShapeData\\Coats";
    let place = folder.data().join(sources.replace('\\', "/"));
    fs::create_dir_all(place.join("character assets")).unwrap();
    for file in ["Long.nif", "character assets/body.nif"] {
        fs::write(place.join(file), nif(&[COAT])).unwrap();
    }
    fs::write(folder.data().join("own.nif"), nif(&[COAT])).unwrap();
    let ask = |made: &str, file: &str| one(&folder, &format!("{made}>{file}"));
    let coat = "meshes\\clothes\\coat\\m\\coat Long Coat 3BA";
    let long = format!("{sources}\\Long.nif");
    let shown = ask(coat, &long);
    assert_eq!(shown["men"], shown["women"]);
    assert_eq!(picture(&folder, &shown["men"])[128][128][3], 255);
    // Its name says more than the file, and no other folder is read.
    for (made, file, why) in [
        ("meshes\\child\\coat Coat", &*long, "is for children"),
        ("meshes\\coat Coat for girls", &*long, "is for children"),
        ("meshes\\coat Nude Coat", &*long, "is no clothing"),
        (
            "meshes\\actors\\character\\character assets\\body Body",
            &*long,
            "has nothing to see besides a body",
        ),
        (
            coat,
            &format!("{sources}\\character assets\\body.nif"),
            "has nothing to see besides a body",
        ),
        (
            coat,
            &format!("{sources}\\..\\..\\..\\..\\own.nif"),
            "is not there",
        ),
        (coat, "own.nif", "is not there"),
        (coat, "meshes\\clothes\\coat\\m\\coat_1.nif", "is not there"),
        (coat, "", "is not there"),
    ] {
        let shown = ask(made, file);
        assert_eq!(shown["why"], *why, "{made} {file}");
        assert!(shown["men"].is_null() && shown["women"].is_null());
    }
}

/// All in one colour.
fn plain(colour: [u8; 3]) -> Vec<u8> {
    let [red, green, blue] = colour;
    dds(b"BGRA", [1, 1], 1, &[blue, green, red, 255])
}

/// The colour in the middle of a coat for men.
fn middle(folder: &Folder, thing: &str) -> [bool; 3] {
    let [red, green, blue, solid] = picture(folder, &one(folder, thing)["men"])[128][128];
    assert_eq!(solid, 255);
    let most = red.max(green).max(blue);
    [red, green, blue].map(|part| part == most)
}

const GREY: [bool; 3] = [true; 3];
const RED: [bool; 3] = [true, false, false];
const GREEN: [bool; 3] = [false, true, false];
const BLUE: [bool; 3] = [false, false, true];

/// A new texture is seen, although nothing about the mesh is new.
#[test]
fn has_the_colours_of_the_textures() {
    let folder = world();
    let coat = "0x801~Skyrim.esm";
    let (grey, name) = (middle(&folder, coat), name(&folder));
    assert_eq!(grey, GREY);
    let file = folder.data().join("textures/clothes/coat.dds");
    let archive = |file: &[u8]| {
        let files: &[Packed] = &[("coat.dds", 0, file)];
        let bytes = archive(105, 0x3, &[("textures\\clothes", files)]);
        fs::write(folder.data().join("Skyrim - Textures0.bsa"), bytes).unwrap();
    };
    archive(&plain([200, 0, 0]));
    assert_eq!(middle(&folder, coat), RED);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(&file, plain([0, 90, 0])).unwrap();
    assert_eq!(middle(&folder, coat), GREEN);
    // One that cannot be read is as none.
    fs::write(&file, b"DDS ").unwrap();
    assert_eq!(middle(&folder, coat), GREY);
    fs::remove_file(&file).unwrap();
    assert_eq!(middle(&folder, coat), RED);
    assert_eq!(self::name(&folder), name);
    // A picture that is damaged is made again.
    fs::write(folder.0.join("out").join(&name), "png").unwrap();
    assert_eq!(middle(&folder, coat), RED);
}

/// Many mods only bring other colours for a coat of the game.
#[test]
fn a_plugin_can_change_the_colours() {
    let folder = world();
    // The part of the mesh, the textures, and the number of the part.
    let change = |set: u32| {
        let set = [&set.to_le_bytes()[..], &[0; 4]].concat();
        let part =
            |name: &str| [&(name.len() as u32).to_le_bytes(), name.as_bytes(), &set].concat();
        [&[2, 0, 0, 0][..], &part("Hood"), &part("Coat")].concat()
    };
    let own = |id: u32| 0x0100_0000 | id;
    let mut world = Made::new(LIGHT, &["Skyrim.esm"])
        .record(
            "TXST",
            own(0x801),
            "Blue",
            &[text("TX00", "Clothes\\Blue.dds")],
        )
        .record(
            "TXST",
            own(0x802),
            "Skin",
            &[text("TX00", "Actors\\Character\\a.dds")],
        );
    for (id, men, women) in [
        (0x810, own(0x801), 0),
        (0x811, 0, own(0x801)),
        (0x812, own(0x802), 0),
    ] {
        let fields = [
            link("RNAM", NORD),
            text("MOD2", COAT_M),
            field("MO2S", &change(men)),
            text("MOD3", COAT_F),
            field("MO3S", &change(women)),
        ];
        world = world.record("ARMA", own(id + 0x100), "", &fields);
        let fields = [link("BOD2", 0x4), link("MODL", own(id + 0x100))];
        world = world.record("ARMO", own(id), "Coat", &fields);
    }
    fs::write(folder.data().join("New.esp"), world.bytes()).unwrap();
    fs::write(folder.list(), "*Skyrim.esm\r\n*New.esp\r\n").unwrap();
    for (file, colour) in [("coat", [200, 0, 0]), ("blue", [0, 0, 50])] {
        let file = folder.data().join(format!("textures/clothes/{file}.dds"));
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, plain(colour)).unwrap();
    }
    let all = ["0x801~Skyrim.esm", "0x810~New.esp", "0x811~New.esp"];
    assert_eq!(all.map(|coat| middle(&folder, coat)), [RED, BLUE, RED]);
    let [old, blue, women] = all.map(|coat| one(&folder, coat));
    assert!(old["men"] != blue["men"] && old["women"] == blue["women"]);
    assert!(old["men"] == women["men"] && old["women"] != women["women"]);
    // It makes a body of the coat.
    let skin = one(&folder, "0x812~New.esp");
    assert_eq!((skin.get("men"), skin["women"].is_string()), (None, true));
}

#[test]
fn says_how_it_is_used_without_anything_to_draw() {
    let folder = world();
    let message = run(&folder, &[], &[]).unwrap_err();
    assert!(message.contains("atrium-clothing picture"), "{message}");
}

/// For a window with hundreds of them.
#[test]
fn takes_a_list_of_things() {
    let folder = world();
    let coats = ["0x801~Skyrim.esm", "0x801~Skyrim.esm|0x802~Skyrim.esm"];
    let list = folder.0.join("things.txt");
    let from = format!("@{}", list.display());
    let missing = run(&folder, &[], &[&from]).unwrap_err();
    assert!(missing.contains("things.txt"), "{missing}");
    fs::write(&list, coats.join("\n")).unwrap();
    let given = run(&folder, &[], &[&from]).unwrap();
    assert_eq!(given, run(&folder, &[], &coats).unwrap());
    assert_eq!(given.len(), 2);
    // An empty list is no mistake.
    fs::write(&list, "").unwrap();
    assert!(run(&folder, &[], &[&from]).unwrap().is_empty());
}

/// What `model` prints.
fn model(folder: &Folder, more: &[&str], sex: &str, thing: &str) -> Value {
    let mut program = Command::new(env!("CARGO_BIN_EXE_atrium-clothing"));
    program.arg("model").arg(folder.data()).arg(folder.list());
    let output = program.args(more).args([sex, thing]).output().unwrap();
    assert!(output.status.success(), "{output:?}");
    serde_json::from_slice(&output.stdout).unwrap()
}

fn bytes(base64: &str) -> Vec<u8> {
    let letters = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    assert_eq!(base64.len() % 4, 0);
    let base64 = base64.trim_end_matches('=').as_bytes();
    let four = |four: &[u8]| {
        let place = |letter: &u8| letters.iter().position(|one| one == letter).unwrap() as u32;
        let bits = four.iter().fold(0, |all, letter| all << 6 | place(letter));
        let bits = bits << (6 * (4 - four.len()));
        bits.to_be_bytes()[1..four.len()].to_vec()
    };
    base64.chunks(4).flat_map(four).collect()
}

fn numbers(base64: &Value) -> Vec<f32> {
    let bytes = bytes(base64.as_str().unwrap());
    let (numbers, rest) = bytes.as_chunks();
    assert!(rest.is_empty());
    numbers
        .iter()
        .map(|four| f32::from_le_bytes(*four))
        .collect()
}

fn texture(folder: &Folder, name: &str, bytes: &[u8]) {
    let path = folder.data().join("textures/clothes").join(name);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}

#[test]
fn a_model_has_the_shapes_and_their_textures() {
    let folder = world();
    // Red on the left and green on the right.
    let two = [[0, 0, 200, 255], [0, 90, 0, 9]].concat();
    texture(&folder, "coat.dds", &dds(b"BGRA", [2, 1], 1, &two));
    let own = |form, name, hole| Plate {
        form,
        textures: name,
        hole,
        ..COAT
    };
    let red: &[&str] = &["textures\\clothes\\coat.dds"];
    let gone: &[&str] = &["textures\\clothes\\gone.dds"];
    let shapes = [
        own(Form::Plain, red, None),
        own(Form::Bones, red, Some(90)),
        own(Form::Plain, gone, Some(90)),
    ];
    mesh(&folder, COAT_M, &nif(&shapes));
    let coat = model(&folder, &[], "men", "0x801~Skyrim.esm");
    let keys = |value: &Value| {
        value
            .as_object()
            .unwrap()
            .keys()
            .cloned()
            .collect::<Vec<_>>()
    };
    assert_eq!(keys(&coat), ["shapes", "textures"]);
    let shapes = coat["shapes"].as_array().unwrap();
    assert_eq!(shapes.len(), 3);
    for shape in shapes {
        let expected = [
            "hole",
            "normals",
            "places",
            "points",
            "texture",
            "triangles",
        ];
        assert_eq!(keys(shape), expected);
        let points = numbers(&shape["points"]);
        let [low, high] = [30., 110.];
        let expected = [
            [-20., 5., low],
            [20., 5., low],
            [-20., 5., high],
            [20., 5., high],
        ];
        assert_eq!(points, expected.concat());
        let normals = numbers(&shape["normals"]);
        assert_eq!(normals.len(), 12);
        assert!(normals.chunks(3).all(|normal| normal[1] > 0.9));
        let places = [[0., 1.], [1., 1.], [0., 0.], [1., 0.]];
        assert_eq!(numbers(&shape["places"]), places.concat());
        let triangles = bytes(shape["triangles"].as_str().unwrap());
        assert_eq!(triangles, [0, 0, 1, 0, 2, 0, 1, 0, 3, 0, 2, 0]);
    }
    // One texture for two of them. Without one there is nothing that could have a hole.
    let looks = shapes
        .iter()
        .map(|shape| [&shape["texture"], &shape["hole"]]);
    let looks: Vec<_> = looks.collect();
    let null = Value::Null;
    let expected = [[&json!(0), &null], [&json!(0), &json!(90)], [&null, &null]];
    assert_eq!(looks, expected);
    let textures = coat["textures"].as_array().unwrap();
    assert_eq!(textures.len(), 1);
    let png = textures[0].as_str().unwrap();
    let png = png.strip_prefix("data:image/png;base64,").unwrap();
    let (kinds, rows) = parts(&bytes(png));
    assert_eq!(kinds, ["IHDR", "IDAT", "IEND"]);
    assert_eq!(rows, [[[200, 0, 0, 255], [0, 90, 0, 9]]]);
    // Women have their own coat, and get the boots of men.
    let coat = model(&folder, &[], "women", "0x801~Skyrim.esm");
    assert_eq!(numbers(&coat["shapes"][0]["points"])[0], -10.);
    let both = "0x801~Skyrim.esm|0x802~Skyrim.esm";
    let both = model(&folder, &[], "women", both);
    assert_eq!(both["shapes"].as_array().unwrap().len(), 2);
}

#[test]
fn a_texture_of_a_model_is_not_too_large() {
    let folder = world();
    let large = vec![9; 1025 * 4 * 4];
    texture(&folder, "coat.dds", &dds(b"BGRA", [1025, 4], 1, &large));
    let coat = model(&folder, &[], "men", "0x801~Skyrim.esm");
    let png = coat["textures"][0].as_str().unwrap();
    let (_, rows) = parts(&bytes(png.split_once(',').unwrap().1));
    assert_eq!((rows.len(), rows[0].len()), (2, 342));
}

const BODY: Plate = Plate {
    name: "Body",
    shader: 5,
    x: [-60., 60.],
    z: [0., 130.],
    textures: &["textures\\actors\\character\\female\\any.dds"],
    ..COAT
};

#[test]
fn a_model_never_has_a_body() {
    let folder = world();
    let coat = |sex| model(&folder, &[], sex, "0x801~Skyrim.esm");
    let before = coat("men");
    mesh(&folder, COAT_M, &nif(&[BODY, COAT]));
    assert_eq!(coat("men"), before);
    assert_eq!(before["shapes"].as_array().unwrap().len(), 1);
    mesh(&folder, COAT_M, &nif(&[BODY]));
    let why = json!({"why": "has nothing to see besides a body"});
    assert_eq!(coat("men"), why);
    assert!(coat("women")["shapes"].is_array());
}

/// The same limits and the same words.
#[test]
fn a_model_says_why_there_is_none_as_a_picture_does() {
    let folder = world();
    mesh(&folder, "silk.nif", &nif(&[COAT]));
    mesh(&folder, "toys/dildo/hat.nif", &nif(&[COAT]));
    mesh(&folder, "cape.nif", b"Gamebryo");
    for thing in [
        "0x806", "0x807", "0x808", "0x809", "0x80B", "0x80C", "0x80D", "0x80E", "0x812", "0x813",
        "0x814", "0x816", "0x900",
    ] {
        let thing = format!("{thing}~Skyrim.esm");
        let why = &one(&folder, &thing)["why"];
        assert!(why.is_string(), "{thing}");
        for sex in ["men", "women"] {
            assert_eq!(
                model(&folder, &[], sex, &thing),
                json!({"why": why}),
                "{thing}"
            );
        }
    }
    let dress = |sex| model(&folder, &[], sex, "0x803~Skyrim.esm");
    assert_eq!(dress("men"), json!({"why": "has no mesh for men"}));
    assert!(dress("women")["shapes"].is_array());
}

/// The answers of both commands for a mesh by its path: how wide it is, or why there is none.
fn by_path(folder: &Folder, more: &[&str], path: &str) -> Result<f32, String> {
    let given = run(folder, more, &[path]).unwrap().remove(0);
    assert_eq!(given["id"], path);
    let [men, women] = ["men", "women"].map(|sex| model(folder, more, sex, path));
    assert_eq!(men, women, "{path}");
    assert_eq!(given.get("why"), men.get("why"), "{path}");
    assert_eq!(given.get("men"), given.get("women"), "{path}");
    if let Some(why) = men.get("why") {
        assert_eq!(given.get("men"), None);
        return Err(why.as_str().unwrap().into());
    }
    pixels(&fs::read(folder.0.join("out").join(given["men"].as_str().unwrap())).unwrap());
    assert_eq!(men["shapes"].as_array().unwrap().len(), 1, "{path}");
    let points = numbers(&men["shapes"][0]["points"]);
    Ok(points[3] - points[0])
}

/// BodySlide builds such ones, and no plugin has to know them.
#[test]
fn a_mesh_can_be_named_by_its_path() {
    let folder = world();
    let plate = |wide| {
        nif(&[
            BODY,
            Plate {
                x: [0., wide],
                ..COAT
            },
        ])
    };
    let mesh = |name: &str, wide| mesh(&folder, name, &plate(wide));
    mesh("armor\\knights\\blackboots.nif", 10.);
    let at = |path: &str| by_path(&folder, &[], path);
    let boots = "meshes\\armor\\knights\\BlackBoots";
    assert_eq!(at(boots), Ok(10.));
    // The one for a slim and a strong body comes before one for all.
    mesh("armor\\knights\\blackboots_1.nif", 20.);
    assert_eq!(at(boots), Ok(20.));
    assert_eq!(at("MESHES/Armor/Knights/blackboots"), Ok(20.));
    assert_eq!(at("meshes\\armor\\knights\\BlackBoots.NIF"), Ok(10.));
    assert_eq!(at("meshes/armor/knights/BlackBoots_1.nif"), Ok(20.));
    // It has the textures that it names.
    texture(&folder, "coat.dds", &plain([200, 0, 0]));
    assert_eq!(middle(&folder, boots), RED);
    // Also before it is deployed.
    let (over, new) = (folder.0.join("over.txt"), folder.0.join("new.nif"));
    fs::write(&new, plate(30.)).unwrap();
    let line = format!("meshes/new/boots_1.nif\t{}", new.display());
    fs::write(&over, line).unwrap();
    let more = ["--over", over.to_str().unwrap()];
    assert_eq!(by_path(&folder, &more, "meshes\\new\\boots"), Ok(30.));
    let gone = Err("is not there".into());
    assert_eq!(at("meshes\\new\\boots"), gone);
    assert_eq!(at("meshes\\armor\\knights"), gone);
    assert_eq!(at("armor\\knights\\BlackBoots"), gone);
}

#[test]
fn a_path_does_not_leave_the_folder() {
    let folder = world();
    fs::create_dir_all(folder.data().join("meshes/deep")).unwrap();
    // It is really there, so only the look of the path can say no.
    fs::write(folder.0.join("outside.nif"), nif(&[COAT])).unwrap();
    assert!(folder.data().join("meshes/../../outside.nif").exists());
    let gone = Err("is not there".to_string());
    for path in [
        "meshes\\..\\..\\outside.nif",
        "meshes/../../outside.nif",
        "meshes/../../outside",
        "meshes\\deep/..\\../../outside",
    ] {
        assert_eq!(by_path(&folder, &[], path), gone, "{path}");
    }
    let outside = folder.0.join("outside.nif");
    let over = folder.0.join("over.txt");
    for path in ["meshes/c:/outside.nif", "meshes/a|b.nif", "meshes/a.nif:b"] {
        fs::write(&over, format!("{path}\t{}", outside.display())).unwrap();
        let more = ["--over", over.to_str().unwrap()];
        assert_eq!(by_path(&folder, &more, path), gone, "{path}");
    }
}

#[test]
fn a_path_to_a_body_or_to_no_clothing_has_nothing() {
    let folder = world();
    let assets = "actors\\character\\character assets";
    // Some bodies have something on that looks like clothes.
    mesh(
        &folder,
        &format!("{assets}\\femalebody_1.nif"),
        &nif(&[BODY, COAT]),
    );
    mesh(&folder, "mod\\torso_1.nif", &nif(&[BODY]));
    let body = Err("has nothing to see besides a body".to_string());
    let at = |path: &str| by_path(&folder, &[], path);
    assert_eq!(at(&format!("meshes\\{assets}\\femalebody")), body);
    assert_eq!(at("meshes\\mod\\torso"), body);
    for (path, why) in [
        ("armor\\Silk Nipple Rings.nif", "is no clothing"),
        ("armor\\chastity\\belt.nif", "is no clothing"),
        ("clothes\\ChildrenClothes\\coat.nif", "is for children"),
    ] {
        mesh(&folder, path, &nif(&[COAT]));
        assert_eq!(at(&format!("meshes\\{path}")), Err(why.into()), "{path}");
    }
}

#[test]
fn a_model_is_for_men_or_for_women() {
    let folder = world();
    let mut program = Command::new(env!("CARGO_BIN_EXE_atrium-clothing"));
    program.arg("model").arg(folder.data()).arg(folder.list());
    let output = program.args(["cats", "0x801~Skyrim.esm"]).output().unwrap();
    let message = String::from_utf8(output.stderr).unwrap();
    assert!(!output.status.success() && message.contains("atrium-clothing model"));
}
