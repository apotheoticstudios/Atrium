//! Reads plugins that the tests write.
mod made_up;

use atrium_plugins::archive::{Packed as Files, unpack};
use atrium_plugins::{Data, Game, Id, Part, Shop, Why, childish};
use flate2::{Compression, write::ZlibEncoder};
use made_up::*;
use std::{fs, io::Write};

const NORD: u32 = 0x13746;
const CHILD: u32 = 0x2C65B;

/// The master of all tests: one adult race, one child race, and Bob.
fn skyrim() -> Made {
    Made::new(MASTER, &[])
        .race(NORD, "NordRace", false)
        .race(CHILD, "SmallRace", true)
        .npc(0x900, "Bob", NORD, &[])
}

fn with(test: &str, plugin: Made) -> Game {
    let folder = Folder::new(test);
    folder.plugins(&[
        ("Skyrim.esm", skyrim().bytes()),
        ("Mod.esp", plugin.bytes()),
    ]);
    folder.game().unwrap()
}

fn addon() -> Made {
    Made::new(0, &["Skyrim.esm"])
}

fn left_out(game: &Game) -> Vec<(String, Why)> {
    game.left_out().map(|n| (n.editor_id, n.why)).collect()
}

#[test]
fn reads_an_npc_with_everything() {
    let faction = |id: u32| field("SNAM", &[&id.to_le_bytes()[..], &[0; 4]].concat());
    let plugin = addon()
        .record(
            "FACT",
            0x0100_0801,
            "BanditFaction",
            &[text("FULL", "Bandits")],
        )
        .record(
            "OTFT",
            0x0100_0802,
            "Rags",
            &[field("INAM", &0x0100_0803_u32.to_le_bytes())],
        )
        .record(
            "ARMO",
            0x0100_0803,
            "RagShirt",
            &[
                text("FULL", "Shirt"),
                link("BOD2", 0x4),
                link("KWDA", 0x0100_0804),
            ],
        )
        .record("KYWD", 0x0100_0804, "ArmorClothing", &[])
        .record(
            "NPC_",
            0x0100_0800,
            "Ann",
            &[
                base(0x21, 0),
                faction(0x0100_0801),
                // Only a script can make it a member of this one.
                field("SNAM", &[4, 8, 0, 1, 0xFF, 0, 0, 0]),
                link("RNAM", NORD),
                link("KWDA", 0x0100_0804),
                // "é" and "’" as Windows-1252 has them.
                field("FULL", b" Ann\xE9e\x92s \0"),
                link("DOFT", 0x0100_0802),
            ],
        );
    let game = with("everything", plugin);
    assert_eq!(adults(&game), ["Bob", "Ann"]);
    let ann = game.adults().nth(1).unwrap();
    assert_eq!(
        (ann.name.as_str(), ann.female, ann.unique),
        ("Année’s", true, true)
    );
    assert_eq!(game.text_id(ann.id), "0x800~Mod.esp");
    assert_eq!(game.race(ann.race.unwrap()).unwrap().editor_id, "NordRace");
    assert_eq!(ann.factions.len(), 1);
    assert_eq!(game.other(ann.factions[0]).unwrap().name, "Bandits");
    let outfit = game.outfit(ann.outfit.unwrap()).unwrap();
    let shirt = game.armor(outfit.items[0]).unwrap();
    assert_eq!(
        (outfit.editor_id.as_str(), shirt.name.as_str(), shirt.slots),
        ("Rags", "Shirt", 4)
    );
    assert_eq!(shirt.keywords, ann.keywords);
}

#[test]
fn the_last_plugin_wins_with_the_whole_record() {
    let game = with("winner", addon().npc(0x900, "Robert", NORD, &[]));
    assert_eq!(adults(&game), ["Robert"]);
    // An adult who becomes a child, and one who cannot be read any more.
    let game = with("winner", addon().npc(0x900, "Robert", CHILD, &[]));
    assert_eq!(left_out(&game), [("Robert".into(), Why::Child)]);
    for flags in [COMPRESSED, DELETED] {
        // Not really compressed, so it cannot be read.
        let fields = [text("EDID", "Robert"), base(0, 0), link("RNAM", NORD)];
        let game = with("winner", addon().flagged("NPC_", 0x900, flags, &fields));
        assert_eq!(left_out(&game), [(String::new(), Why::Unknown)]);
        assert_eq!(game.plugins[1].damaged, usize::from(flags == COMPRESSED));
    }
}

#[test]
fn reads_compressed_records() {
    let fields = [text("EDID", "Robert"), base(0, 0), link("RNAM", NORD)].concat();
    let mut packed = ZlibEncoder::new(Vec::new(), Compression::default());
    packed.write_all(&fields).unwrap();
    let packed = packed.finish().unwrap();
    let read = |size: usize, packed: &[u8]| {
        let data = [&u32::try_from(size).unwrap().to_le_bytes(), packed].concat();
        with(
            "compressed",
            addon().flagged("NPC_", 0x900, COMPRESSED, &[data]),
        )
    };
    assert_eq!(adults(&read(fields.len(), &packed)), ["Robert"]);
    // Damaged ones are not guessed at.
    let half = &packed[..packed.len() / 2];
    for game in [
        read(fields.len() - 1, &packed),
        read(fields.len() + 1, &packed),
        read(fields.len(), half),
    ] {
        assert_eq!(left_out(&game), [(String::new(), Why::Unknown)]);
        assert_eq!(game.plugins[1].damaged, 1);
    }
}

#[test]
fn loads_in_the_order_of_the_game() {
    let folder = Folder::new("order");
    let bob = |name| {
        Made::new(0, &["Skyrim.esm"])
            .npc(0x900, name, NORD, &[])
            .bytes()
    };
    let light = |flags, name| {
        let plugin = Made::new(flags, &["Skyrim.esm", "Update.esm"]);
        plugin.npc(0x0200_0800, name, NORD, &[]).bytes()
    };
    folder.plugins(&[
        ("a.esp", bob("Last")),
        ("light.esp", light(LIGHT, "Light")),
        ("not there.esp", vec![]),
        ("b.esm", bob("Early")),
        ("small.esl", light(0, "Small")),
        ("Off.esp", bob("Off")),
    ]);
    fs::remove_file(folder.data().join("not there.esp")).unwrap();
    let list = fs::read_to_string(folder.list()).unwrap();
    fs::write(folder.list(), list.replace("*Off", "Off")).unwrap();
    // These are active without a line in the list, and the names may differ in upper case.
    fs::write(folder.data().join("skyrim.esm"), skyrim().bytes()).unwrap();
    fs::write(
        folder.data().join("Update.esm"),
        Made::new(MASTER, &[]).bytes(),
    )
    .unwrap();
    fs::write(folder.data().join("cc.esl"), light(MASTER, "Creation")).unwrap();
    fs::write(folder.0.join("Skyrim.ccc"), "cc.esl\r\nccMissing.esl\r\n").unwrap();
    let game = folder.game().unwrap();
    let names: Vec<_> = game.plugins.iter().map(|p| p.name.as_str()).collect();
    let expected = [
        "skyrim.esm",
        "Update.esm",
        "cc.esl",
        "b.esm",
        "small.esl",
        "a.esp",
        "light.esp",
    ];
    assert_eq!(names, expected);
    let npcs: Vec<_> = game
        .adults()
        .map(|n| (n.id.0, n.editor_id.as_str()))
        .collect();
    let light = [
        (0xFE00_0800, "Creation"),
        (0xFE00_1800, "Small"),
        (0xFE00_2800, "Light"),
    ];
    assert_eq!(npcs, [&[(0x900, "Last")], &light[..]].concat());
    let homes: Vec<_> = game.adults().map(|npc| game.text_id(npc.id)).collect();
    let light = ["0x800~cc.esl", "0x800~small.esl", "0x800~light.esp"];
    assert_eq!(homes, [&["0x900~skyrim.esm"], &light[..]].concat());
}

#[test]
fn children_are_never_given_out() {
    let mine = |id: u32| 0x0100_0000 | id;
    let voice = |name| addon().record("VTYP", mine(0x801), name, &[]);
    let race = |name, more: &[Vec<u8>]| {
        let fields = [&[race_data(false, 1.0)], more].concat();
        let plugin = addon().record("VTYP", mine(0x802), "MaleChild", &[]);
        let plugin = plugin.record("RACE", mine(0x801), name, &fields);
        plugin.npc(mine(0x800), "Tim", mine(0x801), &[])
    };
    let cases = [
        (
            "the flag of the race",
            addon().npc(mine(0x800), "Tim", CHILD, &[]),
        ),
        (
            "the name",
            addon().npc(mine(0x800), "WhiterunKid01", NORD, &[]),
        ),
        (
            "the shown name",
            addon().npc(mine(0x800), "Tim", NORD, &[text("FULL", "Orphan boy")]),
        ),
        (
            "the voice",
            voice("MaleChild").npc(mine(0x800), "Tim", NORD, &[link("VTCK", mine(0x801))]),
        ),
        ("the name of the race", race("NordRaceChild", &[])),
        ("a race that is known for it", race("00ElinRace", &[])),
        (
            "the voices of the race",
            race("Folk", &[link("VTCK", mine(0x802))]),
        ),
        (
            "the skeleton",
            race(
                "Folk",
                &[text("ANAM", "Actors\\Character\\skeletonChild.nif")],
            ),
        ),
        (
            "whose armour it wears",
            race("Folk", &[link("RNAM", CHILD)]),
        ),
        ("whose face it has", race("Folk", &[link("NAM8", CHILD)])),
        (
            "a changed race of the game, without its flag",
            addon()
                .race(CHILD, "NordRaceChild", false)
                .npc(mine(0x800), "Tim", CHILD, &[]),
        ),
        (
            "a template",
            addon().npc(mine(0x801), "Tom", CHILD, &[]).from(
                mine(0x800),
                "Tim",
                NORD,
                mine(0x801),
                0,
            ),
        ),
        (
            "one of a list in a list",
            addon()
                .npc(mine(0x801), "Tom", CHILD, &[])
                .list(mine(0x802), "Inner", &[0x900, mine(0x801)])
                .list(mine(0x803), "Outer", &[0x900, mine(0x802), mine(0x803)])
                .from(mine(0x800), "Tim", NORD, mine(0x803), TRAITS),
        ),
    ];
    for (case, plugin) in cases {
        let game = with("children", plugin);
        assert_eq!(adults(&game), ["Bob"], "{case}");
        assert!(
            left_out(&game).iter().all(|(_, why)| *why == Why::Child),
            "{case}"
        );
    }
}

#[test]
fn who_is_not_surely_an_adult_is_left_out() {
    let mine = |id: u32| 0x0100_0000 | id;
    let race = |flags, data: Vec<u8>| {
        let plugin = addon().flagged("RACE", mine(0x801), flags, &[text("EDID", "Folk"), data]);
        plugin.npc(mine(0x800), "Tim", mine(0x801), &[])
    };
    let cases = [
        (
            "no such race",
            addon().npc(mine(0x800), "Tim", mine(0x801), &[]),
        ),
        (
            "no race",
            addon().record("NPC_", mine(0x800), "Tim", &[base(0, 0)]),
        ),
        (
            "the race is something else",
            addon().npc(mine(0x800), "Tim", 0x900, &[]),
        ),
        (
            "a race that cannot be unpacked",
            race(COMPRESSED, race_data(false, 1.0)),
        ),
        ("a deleted race", race(DELETED, race_data(false, 1.0))),
        ("a race without its data", race(0, field("DATA", &[0; 20]))),
        ("a small race", race(0, race_data(false, 0.8))),
        (
            "a size that is no number",
            race(0, race_data(false, f32::NAN)),
        ),
        (
            "a small NPC",
            addon().npc(mine(0x800), "Tim", NORD, &[number("NAM6", 0.7)]),
        ),
        (
            "no such template",
            addon().from(mine(0x800), "Tim", NORD, mine(0x801), 0),
        ),
        (
            "an empty list",
            addon().list(mine(0x801), "Nobody", &[]).from(
                mine(0x800),
                "Tim",
                NORD,
                mine(0x801),
                TRAITS,
            ),
        ),
        (
            "a list with somebody unknown",
            addon().list(mine(0x801), "Some", &[0x900, 0x901]).from(
                mine(0x800),
                "Tim",
                NORD,
                mine(0x801),
                TRAITS,
            ),
        ),
        (
            "a master that is not there",
            Made::new(0, &["Skyrim.esm", "Gone.esm"]).npc(0x0200_0800, "Tim", 0x0100_0801, &[]),
        ),
        (
            "another race of a master that is not there",
            Made::new(0, &["Skyrim.esm", "Gone.esm"])
                .race(0x0100_0802, "Folk", false)
                .npc(0x0200_0800, "Tim", 0x0100_0801, &[]),
        ),
    ];
    for (case, plugin) in cases {
        let game = with("unknown", plugin);
        assert_eq!(adults(&game), ["Bob"], "{case}");
        assert_eq!(left_out(&game), [("Tim".into(), Why::Unknown)], "{case}");
    }
}

#[test]
fn parts_come_from_the_template() {
    let mine = |id: u32| 0x0100_0000 | id;
    let plugin = addon()
        .record(
            "NPC_",
            mine(0x801),
            "Ann",
            &[base(1, 0), link("RNAM", NORD)],
        )
        .list(mine(0x802), "Both", &[0x900, mine(0x801)])
        // Its own race is not there, but nobody will ever see it.
        .from(mine(0x803), "Bandit", mine(0x804), mine(0x802), TRAITS)
        .from(mine(0x805), "Circle", NORD, mine(0x805), TRAITS);
    let game = with("parts", plugin);
    assert_eq!(adults(&game), ["Bob", "Ann", "Bandit", "Circle"]);
    let names = |npc, part| {
        let npc = game.adults().nth(npc).unwrap();
        let sources = game.sources(npc, part);
        let mut names: Vec<_> = sources.iter().map(|n| n.editor_id.as_str()).collect();
        names.sort();
        names
    };
    assert_eq!(names(2, Part::Traits), ["Ann", "Bob"]);
    assert_eq!(names(2, Part::Factions), ["Bandit"]);
    assert!(names(3, Part::Traits).is_empty());
}

#[test]
fn survives_broken_files() {
    let whole = addon()
        .race(0x0100_0801, "Folk", false)
        .npc(0x0100_0800, "Tim", 0x0100_0801, &[])
        .record("KYWD", 0x0100_0802, "Last", &[])
        .bytes();
    let folder = Folder::new("broken");
    let read = |bytes: Vec<u8>| {
        folder.plugins(&[("Skyrim.esm", skyrim().bytes()), ("Mod.esp", bytes)]);
        folder.game().unwrap()
    };
    assert_eq!(adults(&read(whole.clone())), ["Bob", "Tim"]);
    // Cut off anywhere: nobody of the file or of its master is sure any more. The only good places
    // are between two groups, where the file is just a shorter one.
    let size = |at: usize| u32::from_le_bytes(*whole[at + 4..].first_chunk().unwrap()) as usize;
    let mut between = vec![24 + size(0)];
    while between[between.len() - 1] < whole.len() {
        let last = between[between.len() - 1];
        between.push(last + size(last));
    }
    assert_eq!(between.len(), 4);
    for end in 0..whole.len() {
        let game = read(whole[..end].to_vec());
        let shorter = between.iter().position(|at| *at == end);
        let expected: &[_] = match shorter {
            None => &[],
            Some(2) => &["Bob", "Tim"],
            Some(_) => &["Bob"],
        };
        assert_eq!(adults(&game), expected, "{end}");
        assert_eq!(game.plugins[1].broken, shorter.is_none(), "{end}");
    }
    // Any byte wrong: it may say anything, but it does not panic.
    for at in 0..whole.len() {
        for wrong in [0x00, 0x7F, 0xFF] {
            let mut bytes = whole.clone();
            bytes[at] = wrong;
            let _ = left_out(&read(bytes));
        }
    }
}

#[test]
fn reads_long_fields_and_strange_texts() {
    let mut long = field("XXXX", &70_000_u32.to_le_bytes());
    long.extend(b"VMAD\0\0");
    long.extend([0; 70_000]);
    let plugin = Made::new(0x80, &["Skyrim.esm"]).record(
        "NPC_",
        0x0100_0800,
        "Tim",
        &[long, base(0, 0), link("RNAM", NORD), link("FULL", 0x41)],
    );
    let game = with("long", plugin);
    assert_eq!(adults(&game), ["Bob", "Tim"]);
    // The name is the number of a text in another file, not the letter "A".
    assert_eq!(game.adults().nth(1).unwrap().name, "");
}

#[test]
fn the_player_is_not_an_npc_for_rules() {
    let game = with("player", addon().npc(0x7, "Player", NORD, &[]));
    assert_eq!(adults(&game), ["Bob"]);
}

#[test]
fn knows_the_names_of_children() {
    // From the plugins of the game, and how mods name them.
    for name in [
        "NordRaceChild",
        "BretonRaceChildVampire",
        "WERJ04Kid01",
        "ChildOutfit03",
        "FemaleChild",
        "BYOHRelationshipAdoptableFaction",
        "HonorhallKidsIgnoreCrimeFaction",
        "dunBluePalaceWingLittlePelagius",
        "RSKid01",
        "Little girl",
        "my_loli_race",
    ] {
        assert!(childish(name), "{name}");
    }
    for name in [
        "NordRace",
        "MaleYoungEager",
        "IdgrodTheYounger",
        "WIMournGirlfriendFaction",
        "RiftenHonorhallOrphanageFaction",
        "HirelingJenassa",
        "KidnapperBoss",
        "InfantryCaptain",
        "TavernCanteen",
        "",
    ] {
        assert!(!childish(name), "{name}");
    }
}

#[test]
fn finds_records_by_name_and_number() {
    let game = with("find", addon().npc(0x0100_0900, "bob", NORD, &[]));
    let find = |text: &str| game.find(text).map(|id| game.text_id(id));
    let [first, last] = ["0x900~Skyrim.esm", "0x900~Mod.esp"].map(|id| Some(id.to_string()));
    // The later plugin counts if two have the same name.
    assert_eq!(find("BOB"), last);
    assert_eq!(find("0x000900 ~ mod.esp"), last);
    assert_eq!(find("0x900"), first);
    for gone in ["Ann", "0x900~Gone.esp", "x~Mod.esp"] {
        assert_eq!(find(gone), None);
    }
}

#[test]
fn knows_which_races_a_piece_is_for() {
    let race = |made: Made, id, name, more: &[Vec<u8>]| {
        made.record("RACE", id, name, &[&[race_data(false, 1.0)], more].concat())
    };
    let made = race(addon(), 0x0100_0800, "VampireRace", &[link("RNAM", NORD)]);
    let made = race(made, 0x0100_0801, "WolfRace", &[])
        .record("ARMA", 0x0100_0802, "Mesh", &[link("RNAM", NORD)])
        .record("ARMO", 0x0100_0803, "Coat", &[link("MODL", 0x0100_0802)])
        .record("ARMO", 0x0100_0804, "Ghost", &[]);
    let game = with("races", made);
    let wears = |race: &str, armor: &str| {
        let race = game.race(game.find(race).unwrap()).unwrap();
        game.can_wear(race, game.armor(game.find(armor).unwrap()).unwrap())
    };
    assert!(wears("NordRace", "Coat"));
    assert!(wears("VampireRace", "Coat"));
    assert!(!wears("WolfRace", "Coat"));
    assert!(!wears("NordRace", "Ghost"));
}

/// A mod that has a mesh of its own for women, and for men one of the game.
#[test]
fn knows_what_is_only_made_for_women() {
    let piece = |made: Made, id, name, [men, women]: [&str; 2]| {
        let models = [("MOD2", men), ("MOD3", women)];
        let models = models.iter().filter(|(_, path)| !path.is_empty());
        let models = models.map(|(kind, path)| text(kind, path));
        let fields: Vec<_> = [link("RNAM", NORD)].into_iter().chain(models).collect();
        made.record("ARMA", id + 0x100, "", &fields).record(
            "ARMO",
            id,
            name,
            &[link("MODL", id + 0x100)],
        )
    };
    let (old, robe) = (["armor\\Old_1.nif", "armor\\OldF_1.nif"], ["Robe.nif"; 2]);
    let game = piece(skyrim(), 0xA00, "Old", old);
    let game = piece(game, 0xA01, "Robe", robe);
    // The files of the game itself may do it.
    let game = piece(game, 0xA02, "Mixed", [old[0], "armor\\New.nif"]);
    let own = |id: u32| 0x0100_0000 | id;
    let all = [
        ("Dress", [old[0], "my\\Dress.nif"]),
        // The same file, written in another way.
        ("Gown", ["Meshes/Armor/old_1.NIF", "my\\Gown.nif"]),
        ("Top", ["", "my\\Top.nif"]),
        ("Suit", ["my\\Suit.nif", "my\\SuitF.nif"]),
        ("Copy", old),
        ("Cap", [old[0], ""]),
    ];
    let mod_ = all.into_iter().zip(0x800..);
    let mod_ = mod_.fold(addon(), |made, ((name, meshes), id)| {
        piece(made, own(id), name, meshes)
    });
    // A mod with a better look for something of the game.
    let mod_ = piece(mod_, 0xA00, "Old", [old[0], "my\\Better.nif"]);
    let folder = Folder::new("plugins-for-women");
    folder.plugins(&[("Skyrim.esm", game.bytes()), ("Mod.esp", mod_.bytes())]);
    let game = folder.game().unwrap();
    let nord = game.race(game.find("NordRace").unwrap()).unwrap();
    let those = |test: &dyn Fn(&atrium_plugins::Armor) -> bool| {
        let all = game.armors().filter(|armor| test(armor));
        let mut all: Vec<_> = all.map(|armor| armor.editor_id.clone()).collect();
        all.sort();
        all
    };
    assert_eq!(
        those(&|armor| game.only_for_women(nord, armor)),
        ["Dress", "Gown", "Top"]
    );
    assert_eq!(those(&|armor| game.leaves_a_hole(nord, armor)), ["Top"]);
}

#[test]
fn knows_the_meshes_of_a_piece() {
    let mesh = |made: Made, id, races: &[Vec<u8>], models: &[(&str, &str)]| {
        let models = models.iter().map(|(kind, path)| text(kind, path));
        let fields: Vec<_> = races.iter().cloned().chain(models).collect();
        made.record("ARMA", id, "Mesh", &fields)
    };
    let race = |made: Made, id, name, child, more: &[Vec<u8>]| {
        made.record("RACE", id, name, &[&[race_data(child, 1.0)], more].concat())
    };
    let made = race(
        addon(),
        0x0100_0800,
        "VampireRace",
        false,
        &[link("RNAM", NORD)],
    );
    let made = race(made, 0x0100_0801, "WolfRace", false, &[]);
    let made = race(made, 0x0100_0809, "SmallRace", true, &[link("RNAM", NORD)]);
    let nord = [link("RNAM", NORD)];
    // MOD4 is what the player sees of their own arms.
    let both = [
        ("MOD2", "a\\Coat_1.nif"),
        ("MOD3", "a\\CoatF_1.nif"),
        ("MOD4", "a\\Arms.nif"),
    ];
    let made = mesh(made, 0x0100_0802, &nord, &both);
    let made = mesh(made, 0x0100_0803, &nord, &[("MOD2", "belt.nif")]);
    let made = mesh(made, 0x0100_0804, &nord, &[]);
    let wolf = [link("RNAM", 0x0100_0801)];
    let made = mesh(made, 0x0100_0805, &wolf, &[("MOD2", "wolf.nif")]);
    let addons = [2, 3, 4, 5].map(|n| link("MODL", 0x0100_0800 + n));
    let game = with("meshes", made.record("ARMO", 0x0100_0806, "Coat", &addons));
    let coat = game.armor(game.find("Coat").unwrap()).unwrap();
    let meshes = |race: &str, female| {
        let race = game.race(game.find(race).unwrap()).unwrap();
        game.meshes(race, coat, female)
    };
    assert_eq!(meshes("NordRace", false), ["a\\Coat_1.nif", "belt.nif"]);
    assert_eq!(meshes("VampireRace", true), ["a\\CoatF_1.nif", "belt.nif"]);
    assert_eq!(meshes("WolfRace", true), ["wolf.nif"]);
    assert_eq!(meshes("SmallRace", false), [""; 0]);
}

#[test]
fn finds_the_textures_that_a_plugin_changes() {
    let part = |name: &str, set: u32| {
        let size = name.len() as u32;
        let parts = [
            &size.to_le_bytes(),
            name.as_bytes(),
            &set.to_le_bytes(),
            &[7, 0, 0, 0],
        ];
        parts.concat()
    };
    let change = |kind, count: u32, parts: &[Vec<u8>]| {
        field(kind, &[&count.to_le_bytes()[..], &parts.concat()].concat())
    };
    let (red, empty, gone) = (0x0100_0801, 0x0100_0802, 0x0100_0803);
    let men = [
        part("Belt", empty),
        part("Coat:0", red),
        part("Hat", gone),
        part("Hat", 0),
    ];
    let world = |name: u32, women: &str, more: Vec<u8>| {
        let fields = [
            link("RNAM", NORD),
            link("MODL", 0x0100_0809),
            text("MOD2", "coat.nif"),
            change("MO2S", 4, &men),
            text("MOD3", women),
            more,
        ];
        let made = addon()
            .record(
                "TXST",
                red,
                "Red",
                &[text("TX00", "Clothes\\Red.dds"), text("TX01", "n.dds")],
            )
            .record("TXST", empty, "Empty", &[]);
        let made = made.race(0x0100_0809, "SmallRace", true);
        let made = made.record("ARMA", 0x0100_0804, "", &fields);
        let made = made.record("ARMO", 0x0100_0805, "Coat", &[link("MODL", 0x0100_0804)]);
        with(&format!("recoloured-{name}"), made)
    };
    let of = |game: &Game, race: &str, female| {
        let coat = game.armor(game.find("Coat").unwrap()).unwrap();
        let race = game.race(game.find(race).unwrap()).unwrap();
        game.recoloured(race, coat, female)
    };
    let red_coat = vec![vec![("coat:0".to_string(), "Clothes\\Red.dds".to_string())]];
    let hood = change("MO3S", 1, &[part("Hood", red)]);
    let game = world(0, "", hood.clone());
    assert_eq!(of(&game, "NordRace", false), red_coat);
    // Without a mesh of their own, women have the one for men and its colours.
    assert_eq!(of(&game, "NordRace", true), red_coat);
    assert_eq!(of(&game, "SmallRace", false), Vec::<Vec<_>>::new());
    let game = world(1, "coat_f.nif", hood);
    let red_hood = vec![vec![("hood".to_string(), "Clothes\\Red.dds".to_string())]];
    assert_eq!(of(&game, "NordRace", true), red_hood);
    // One that says more than it has.
    let short = part("Cape", red)[..6].to_vec();
    let game = world(
        2,
        "coat_f.nif",
        change("MO3S", u32::MAX, &[part("Hood", red), short]),
    );
    assert_eq!(of(&game, "NordRace", true), red_hood);
    let game = world(3, "coat_f.nif", field("MO3S", &[1]));
    assert_eq!(of(&game, "NordRace", true), [vec![]]);
}

#[test]
fn says_what_an_npc_is_like_after_the_game_picked_one() {
    let made = addon()
        .list(0x0100_0800, "List", &[0x0100_0801, 0x900])
        .list(0x0100_0803, "Deeper", &[0x0100_0804])
        .from(0x0100_0801, "Ann", NORD, 0x0100_0803, TRAITS)
        .npc(0x0100_0804, "Eva", NORD, &[])
        .from(0x0100_0805, "Someone", NORD, 0x0100_0800, TRAITS);
    let game = with("picked", made);
    let npc = |name: &str| game.adults().find(|npc| npc.editor_id == name).unwrap();
    let names = |npcs: Vec<&atrium_plugins::Npc>| -> Vec<String> {
        let mut names: Vec<_> = npcs.iter().map(|npc| npc.editor_id.clone()).collect();
        names.sort();
        names
    };
    let someone = npc("Someone");
    assert_eq!(names(game.picks(someone)), ["Ann", "Bob"]);
    assert_eq!(names(game.sources(someone, Part::Traits)), ["Bob", "Eva"]);
    let with = |name| names(game.sources_with(someone, Part::Traits, Some(npc(name))));
    assert_eq!(with("Bob"), ["Bob"]);
    assert_eq!(with("Ann"), ["Eva"]);
    assert_eq!(names(game.sources(someone, Part::Factions)), ["Someone"]);
    let users: Vec<_> = game.users().of(npc("Eva").id).collect();
    assert_eq!(users, [npc("Ann").id, someone.id]);
}

/// The file with the texts of a plugin.
fn strings(texts: &[(u32, &str)]) -> Vec<u8> {
    let (mut places, mut data) = (Vec::new(), Vec::new());
    for (number, text) in texts {
        let at = u32::try_from(data.len()).unwrap();
        places.extend([number.to_le_bytes(), at.to_le_bytes()].concat());
        data.extend([text.as_bytes(), b"\0"].concat());
    }
    let count = u32::try_from(texts.len()).unwrap();
    let size = u32::try_from(data.len()).unwrap();
    [
        &count.to_le_bytes()[..],
        &size.to_le_bytes(),
        &places,
        &data,
    ]
    .concat()
}

/// An archive with a file in a folder before the one that is looked for.
fn with_strings(version: u32, flags: u32, size_flag: u32, name: &str, data: &[u8]) -> Vec<u8> {
    let other: &[Packed] = &[("a.swf", size_flag, b"other")];
    let folders = [
        ("interface", other),
        ("strings", &[(name, size_flag, data)]),
    ];
    archive(version, flags, &folders)
}

/// Two texts of a test, packed by the program `lz4`: 7 is "Lydia", 9 is a long one.
const PACKED: &[u8] = b"\x04\x22\x4D\x18\x64\x40\xA7\x33\x00\x00\x00\xA2\x02\x00\x00\x00\x43\x01\
    \x00\x00\x07\x00\x01\x00\xD2\x09\x00\x00\x00\x06\x00\x00\x00Lydia\x06\x00\xAF, the very\
    \x05\x00\xFF\x16\x60loyal\x00\x00\x00\x00\x00\x42\xDC\x7F\xA8";

#[test]
fn reads_the_names_that_the_game_shows() {
    let folder = Folder::new("names");
    let npc = |id, name| {
        let fields = [
            text("EDID", "Housecarl"),
            base(0, 0),
            link("RNAM", NORD),
            link("FULL", name),
        ];
        move |made: Made| made.flagged("NPC_", id, 0, &fields)
    };
    let own = Made::new(LOCALIZED, &["Skyrim.esm"]);
    let own = npc(0x0100_0801, 9)(npc(0x0100_0800, 7)(own));
    folder.plugins(&[("Skyrim.esm", skyrim().bytes()), ("Mod.esp", own.bytes())]);
    let names = || -> Vec<String> {
        let game = folder.game().unwrap();
        assert_eq!(game.plugins[1].damaged, 0);
        game.adults().skip(1).map(|npc| npc.name.clone()).collect()
    };
    let long = format!("Lydia, the {}loyal", "very ".repeat(60));
    let both = strings(&[(7, "Lydia"), (9, &long)]);
    let bsa = folder.data().join("Mod.bsa");
    assert_eq!(names(), ["", ""]);

    let zlib = {
        let mut packed = ZlibEncoder::new(Vec::new(), Compression::default());
        packed.write_all(&both).unwrap();
        packed.finish().unwrap()
    };
    let size = u32::try_from(both.len()).unwrap().to_le_bytes();
    let (zlib, lz4) = ([&size, &zlib[..]].concat(), [&size, PACKED].concat());
    let with_name = [b"\x05a.swf", &lz4[..]].concat();
    let file = "Mod_English.STRINGS";
    let other = 0x4000_0000;
    for (what, bytes) in [
        ("plain", with_strings(105, 0x3, 0, file, &both)),
        ("packed", with_strings(105, 0x7, 0, file, &lz4)),
        (
            "only this one packed",
            with_strings(105, 0x3, other, file, &lz4),
        ),
        (
            "only this one not packed",
            with_strings(105, 0x7, other, file, &both),
        ),
        (
            "with its name",
            with_strings(105, 0x107, 0, file, &with_name),
        ),
        ("old", with_strings(104, 0x7, 0, file, &zlib)),
    ] {
        fs::write(&bsa, &bytes).unwrap();
        assert_eq!(names(), ["Lydia", &long], "{what}");
        if what == "with its name" {
            // A damaged archive only means that there are no names.
            for end in (0..bytes.len()).step_by(11) {
                fs::write(&bsa, &bytes[..end]).unwrap();
                names();
            }
            for at in bytes.len() - PACKED.len()..bytes.len() {
                let mut bytes = bytes.clone();
                bytes[at] = 0;
                fs::write(&bsa, bytes).unwrap();
                names();
            }
        }
    }
    let french = with_strings(105, 0x3, 0, "mod_french.strings", &strings(&[(7, "Lydie")]));
    fs::write(&bsa, french).unwrap();
    assert_eq!(names(), ["Lydie", ""]);

    // Files in the folder win over the archive, as in the game, and English over others.
    fs::create_dir(folder.data().join("Strings")).unwrap();
    for (language, name) in [
        ("Danish", "Lydi"),
        ("ENGLISH", "Lydia"),
        ("french", "Lydie"),
    ] {
        let path = folder
            .data()
            .join(format!("Strings/Mod_{language}.STRINGS"));
        fs::write(path, strings(&[(7, name)])).unwrap();
    }
    let path = folder.data().join("Strings/Mod_English.DLSTRINGS");
    fs::write(path, strings(&[(7, "Wrong")])).unwrap();
    assert_eq!(names(), ["Lydia", ""]);
}

#[test]
fn a_name_in_another_file_can_show_a_child() {
    let folder = Folder::new("child-names");
    let fields = [
        text("EDID", "Tim"),
        base(0, 0),
        link("RNAM", NORD),
        link("FULL", 7),
    ];
    let own = Made::new(LOCALIZED, &["Skyrim.esm"]).flagged("NPC_", 0x0100_0800, 0, &fields);
    folder.plugins(&[("Skyrim.esm", skyrim().bytes()), ("Mod.esp", own.bytes())]);
    fs::create_dir(folder.data().join("Strings")).unwrap();
    let path = folder.data().join("Strings/Mod_English.STRINGS");
    fs::write(path, strings(&[(7, "Orphan boy")])).unwrap();
    assert_eq!(
        left_out(&folder.game().unwrap()),
        [("Tim".into(), Why::Child)]
    );
}

#[test]
fn can_know_every_record() {
    let made = addon()
        .record("SPEL", 0x0100_0800, "Spark", &[])
        .record("TXST", 0x0100_0803, "Red", &[])
        .record("CELL", 0x0100_0801, "Room", &[]);
    let folder = Folder::new("everything-else");
    folder.plugins(&[("Skyrim.esm", skyrim().bytes()), ("Mod.esp", made.bytes())]);
    let there = |game: &Game, text: &str| game.find(text).is_some_and(|id| game.kind(id).is_some());
    let game = Game::read_everything(&Data::new(folder.data()), &folder.list()).unwrap();
    for text in ["Spark", "Red", "0x800~Mod.esp", "Bob", "0x900~Skyrim.esm"] {
        assert!(there(&game, text), "{text}");
    }
    assert!(!there(&game, "Room") && !there(&game, "0x802~Mod.esp"));
    assert_eq!(adults(&game), ["Bob"]);
    assert!(!there(&folder.game().unwrap(), "Spark"));
}

#[test]
fn knows_what_somebody_can_have() {
    let world = skyrim()
        .flagged("ARMO", 0x700, 0x4, &[text("EDID", "Skin")])
        .flagged("WEAP", 0x701, 0x4, &[text("EDID", "Claw")])
        .record("WEAP", 0x702, "Axe", &[]);
    let made = addon().record("ARMO", 0x700, "Skin", &[]);
    let folder = Folder::new("can-have");
    folder.plugins(&[("Skyrim.esm", world.bytes()), ("Mod.esp", made.bytes())]);
    let game = folder.game().unwrap();
    // The last plugin counts.
    assert!(game.can_have(Id(0x700)) && !game.can_have(Id(0x701)) && game.can_have(Id(0x702)));
    let mut weapons: Vec<_> = game.weapons().map(|weapon| &weapon.editor_id).collect();
    weapons.sort();
    assert_eq!(weapons, ["Axe", "Claw"]);
    assert!(game.weapon(Id(0x700)).is_none() && game.armors().any(|armor| armor.id.0 == 0x700));
}

#[test]
fn writes_outfits_that_it_can_read_again() {
    let coat = |id: u32, name| {
        let world = Made::new(LIGHT, &["Skyrim.esm"]);
        world.record("ARMO", 0x0100_0000 | id, name, &[link("BOD2", 0x4)])
    };
    let folder = Folder::new("made-outfits");
    let skyrim = skyrim().record("ARMO", 0x12E49, "Boots", &[link("BOD2", 0x80)]);
    let mut plugins = vec![
        ("Skyrim.esm", skyrim.bytes()),
        ("Unused.esp", coat(0x800, "Unused").bytes()),
        ("Light.esp", coat(0xABC, "Coat").bytes()),
    ];
    folder.plugins(&plugins);
    let mut game = folder.game().unwrap();
    let [boots, coat] = ["Boots", "Coat"].map(|name| game.find(name).unwrap());
    let both = vec![boots, coat];
    let wanted = [vec![coat], both.clone()].into();
    game.make_outfits("Ours.esp", &wanted);
    let id_of = |game: &Game, items: &Vec<Id>| {
        let outfit = game.outfits().find(|outfit| outfit.items == *items);
        outfit.map(|outfit| game.text_id(outfit.id))
    };
    let first = [&both, &vec![coat]].map(|items| id_of(&game, items).unwrap());
    assert_eq!(first, ["0x800~Ours.esp", "0x801~Ours.esp"]);

    let used = game.outfits().map(|outfit| outfit.id).collect();
    let (bytes, needs) = game.plugin_with(&used);
    assert_eq!(needs, ["Skyrim.esm", "Light.esp"]);
    plugins.push(("Ours.esp", bytes));
    folder.plugins(&plugins);
    let mut game = folder.game().unwrap();
    let ours = game.plugin("Ours.esp").unwrap();
    assert_eq!((ours.light, ours.broken, ours.damaged), (true, false, 0));
    assert_eq!(ours.masters, ["Skyrim.esm", "Light.esp"]);
    assert_eq!(
        [&both, &vec![coat]].map(|items| id_of(&game, items).unwrap()),
        first
    );

    // What is known keeps its ID, and an ID that is free now is not used for something else.
    game.make_outfits("ours.esp", &[vec![boots], vec![coat]].into());
    assert_eq!(id_of(&game, &both), None);
    assert_eq!(id_of(&game, &vec![coat]).unwrap(), "0x801~ours.esp");
    assert_eq!(id_of(&game, &vec![boots]).unwrap(), "0x802~ours.esp");

    // There is room for 2048, and then the ID that is free is used after all.
    let many = |count| (0..count).map(|n| vec![coat; n + 1]).collect();
    assert_eq!(game.make_outfits("Ours.esp", &many(2048)), 0);
    assert_eq!(game.outfits().count(), 2048);
    assert_eq!(game.make_outfits("Ours.esp", &many(3000)), 952);
    assert_eq!(game.outfits().count(), 2048);
}

#[test]
fn an_outfit_plugin_needs_at_most_250_others() {
    let coat = Made::new(LIGHT, &[]).record("ARMO", 0x800, "Coat", &[link("BOD2", 0x4)]);
    let names: Vec<_> = (0..260).map(|n| format!("Mod{n:03}.esp")).collect();
    let mut plugins = vec![("Skyrim.esm", skyrim().bytes())];
    plugins.extend(names.iter().map(|name| (name.as_str(), coat.bytes())));
    let folder = Folder::new("many-masters");
    folder.plugins(&plugins);
    let mut game = folder.game().unwrap();
    let coats: Vec<_> = names
        .iter()
        .map(|n| game.find(&format!("0x800~{n}")).unwrap())
        .collect();
    // The last one that has room, together with one that is in the list already.
    let two = vec![coats[249], coats[1]];
    let coats = coats.into_iter().map(|id| vec![id]).chain([two]).collect();
    assert_eq!(game.make_outfits("Ours.esp", &coats), 10);
    let used = game.outfits().map(|outfit| outfit.id).collect();
    let (bytes, needs) = game.plugin_with(&used);
    assert_eq!((used.len(), needs.len()), (251, 250));

    // All of them are still the same after reading it.
    plugins.push(("Ours.esp", bytes));
    folder.plugins(&plugins);
    let again = folder.game().unwrap();
    for id in used {
        assert_eq!(again.outfit(id), game.outfit(id));
    }
}

#[test]
fn finds_a_file_in_all_archives() {
    let folder = Folder::new("archives");
    let unpacked = strings(&[
        (7, "Lydia"),
        (9, &format!("Lydia, the {}loyal", "very ".repeat(60))),
    ]);
    let size = u32::try_from(unpacked.len()).unwrap().to_le_bytes();
    let packed = [&size, PACKED].concat();
    let made = Made::new(MASTER, &[]).bytes();
    folder.plugins(&[("Skyrim.esm", made.clone()), ("A Mod.esp", made)]);
    let write = |name: &str, folders: &[(&str, &[Packed])]| {
        fs::write(folder.data().join(name), archive(105, 0x3, folders)).unwrap();
    };
    write(
        "Skyrim - Meshes0.bsa",
        &[
            (
                "meshes",
                &[("a.nif", 0, b"of the game"), ("b.nif", 0, b"b")],
            ),
            ("textures", &[("a.dds", 0, b"other")]),
        ],
    );
    write(
        "A Mod.bsa",
        &[("Meshes\\In", &[("C.nif", 0x4000_0000, &packed)])],
    );
    write(
        "A Mod - Textures.bsa",
        &[("meshes", &[("a.nif", 0, b"of the mod")])],
    );
    fs::write(folder.data().join("Damaged.bsa"), "BSA").unwrap();
    let data = Data::new(folder.data());
    let files = Files::read(&folder.game().unwrap(), &data, "meshes").unwrap();
    let read = |file: &str, most: usize| {
        let (archive, place) = files.find(file)?;
        unpack(archive, place, most)
    };
    assert_eq!(read(r"meshes\a.nif", 100).unwrap(), b"of the mod");
    assert_eq!(read(r"meshes\b.nif", 1).unwrap(), b"b");
    assert_eq!(read(r"meshes\in\c.nif", unpacked.len()).unwrap(), unpacked);
    for (file, most) in [
        // Too large as it is, or only after unpacking.
        (r"meshes\a.nif", 9),
        (r"meshes\in\c.nif", unpacked.len() - 1),
        (r"textures\a.dds", 100),
        (r"meshes\gone.nif", 100),
    ] {
        assert_eq!(read(file, most), None, "{file}");
    }
}

#[test]
fn reads_a_folder_of_an_archive() {
    let folder = Folder::new("archive");
    let path = folder.data().join("Mod.bsa");
    let long = format!("Lydia, the {}loyal", "very ".repeat(60));
    let unpacked = strings(&[(7, "Lydia"), (9, &long)]);
    let size = u32::try_from(unpacked.len()).unwrap().to_le_bytes();
    let packed = [&size, PACKED].concat();
    let texts: &[Packed] = &[
        ("Mod_ENGLISH.txt", 0, b"$One\tOne"),
        ("mod_french.txt", 0x4000_0000, &packed),
        ("readme.md", 0, b"Hello"),
    ];
    let folders = [
        ("interface", &[("a.swf", 0, &b"other"[..])][..]),
        ("Interface\\Translations", texts),
        ("interface\\translations\\old", &[("b.txt", 0, b"old")]),
    ];
    let good = archive(105, 0x3, &folders);
    let read = |name: &str, end: &str| {
        let files = atrium_plugins::archive::read(&path, name, |file| file.ends_with(end));
        let files = files.into_iter().map(|(name, data)| (name, data.len()));
        files.collect::<Vec<_>>()
    };
    let file = |name: &str, size| (name.to_string(), size);
    let both = [
        file("mod_english.txt", 8),
        file("mod_french.txt", unpacked.len()),
    ];
    let wanted = r"interface\translations";
    assert_eq!(read(wanted, ".txt"), []);
    fs::write(&path, &good).unwrap();
    assert_eq!(read(wanted, ".txt"), both);
    assert_eq!(read(wanted, "_english.txt"), both[..1]);
    assert_eq!(read(r"INTERFACE\Translations\Old", ""), [file("b.txt", 3)]);
    // Only what is directly in it.
    assert_eq!(read("interface", ""), [file("a.swf", 5)]);
    for name in ["translations", "", "strings"] {
        assert_eq!(read(name, ""), []);
    }

    // One damaged file does not take the others with it.
    let at = good.windows(4).position(|four| four == b"\x04\x22\x4D\x18");
    let mut damaged = good.clone();
    damaged[at.unwrap()] = 0;
    fs::write(&path, damaged).unwrap();
    assert_eq!(read(wanted, ".txt"), both[..1]);
    // Like a 105, but nobody knows what is different in it.
    let mut newer = good.clone();
    newer[4] = 106;
    fs::write(&path, newer).unwrap();
    assert_eq!(read(wanted, ".txt"), []);
    for end in (0..good.len()).step_by(7) {
        fs::write(&path, &good[..end]).unwrap();
        let read = read(wanted, ".txt");
        assert!(read.iter().all(|file| both.contains(file)), "{end}");
    }
}

#[test]
fn knows_all_plugins_that_have_an_npc() {
    let folder = Folder::new("plugins-of");
    let changes = |flags| Made::new(flags, &["Skyrim.esm"]).npc(0x900, "Bob", NORD, &[]);
    let gone = Made::new(0, &["Skyrim.esm"]).flagged("NPC_", 0x900, DELETED, &[]);
    let own = |made: Made| made.npc(0x0100_0800, "Ann", NORD, &[]);
    folder.plugins(&[
        ("Skyrim.esm", skyrim().bytes()),
        // Twice in the same one.
        ("B.esp", changes(0).npc(0x900, "Bob", NORD, &[]).bytes()),
        ("Other.esp", own(Made::new(0, &["Skyrim.esm"])).bytes()),
        ("A.esp", own(changes(LIGHT)).bytes()),
    ]);
    let of = |id: &str| {
        let game = folder.game().unwrap();
        let id = game.find(id).unwrap();
        let names = game.plugins_of(id).map(|plugin| plugin.name.clone());
        names.collect::<Vec<_>>()
    };
    assert_eq!(of("0x900~Skyrim.esm"), ["Skyrim.esm", "B.esp", "A.esp"]);
    assert_eq!(of("0x800~Other.esp"), ["Other.esp"]);
    assert_eq!(of("0x800~A.esp"), ["A.esp"]);
    // Only for NPCs.
    assert_eq!(of("NordRace"), [""; 0]);
    // One that deletes the NPC has a record of it as well.
    fs::write(folder.data().join("B.esp"), gone.bytes()).unwrap();
    assert_eq!(of("0x900~Skyrim.esm"), ["Skyrim.esm", "B.esp", "A.esp"]);
}

/// Whether men and women lack the mesh of each piece.
#[test]
fn knows_which_meshes_are_missing() {
    let piece = |world: Made, id: u32, men: &str, women: &str| {
        let mut mesh = vec![link("RNAM", 0x800), text("MOD2", men)];
        mesh.extend((!women.is_empty()).then(|| text("MOD3", women)));
        let world = world.record("ARMA", id + 0x100, "", &mesh);
        world.record("ARMO", id, "", &[link("MODL", id + 0x100)])
    };
    let mut world = Made::new(MASTER, &[]).race(0x800, "Nord", false);
    for (id, men, women) in [
        (0xA00, "Armor\\Iron.nif", ""),
        (
            0xA01,
            "/meshes/armor/iron.nif",
            "Data\\Meshes\\loose/one.nif",
        ),
        (0xA02, "armor\\iron.nif", "armor\\gone.nif"),
        (0xA03, "gone.nif", ""),
        // The same name in another folder does not help.
        (0xA04, "armor\\sub\\iron.nif", "top.nif"),
        (0xA05, "", ""),
    ] {
        world = piece(world, id, men, women);
    }
    let folder = Folder::new("missing-meshes");
    folder.plugins(&[("Skyrim.esm", world.bytes())]);
    let data = folder.data();
    fs::create_dir_all(data.join("meshes/loose")).unwrap();
    fs::write(data.join("meshes/loose/one.nif"), "").unwrap();
    let missing = || {
        let mut game = folder.game().unwrap();
        game.look_for_meshes(&Data::new(&data)).unwrap();
        let race = game.race(Id(0x800)).unwrap();
        let lacks = |id, female| game.lacks_mesh(race, game.armor(Id(id)).unwrap(), female);
        (0xA00..0xA06)
            .map(|id| [lacks(id, false), lacks(id, true)])
            .collect::<Vec<_>>()
    };
    let nothing = vec![[false; 2]; 6];
    // Without the archives of the game nobody knows.
    assert_eq!(missing(), nothing);

    let files: [(&str, &[Packed]); 4] = [
        (
            "Meshes\\Armor",
            &[("other.nif", 0, b""), ("IRON.nif", 0, b"")],
        ),
        ("textures\\armor", &[("gone.nif", 0, b"")]),
        ("meshes", &[("Top.nif", 0, b"")]),
        ("meshes2", &[("gone.nif", 0, b"")]),
    ];
    let bytes = archive(105, 0x3, &files);
    fs::write(data.join("Skyrim - Meshes0.bsa"), &bytes).unwrap();
    let mut some = nothing.clone();
    (some[2], some[3], some[4]) = ([false, true], [true, true], [true, false]);
    assert_eq!(missing(), some);

    // An archive that cannot be read may have them.
    fs::write(data.join("Mod.bsa"), &bytes[..bytes.len() - 5]).unwrap();
    assert_eq!(missing(), nothing);
    let gone: &[Packed] = &[("gone.nif", 0, b"")];
    let of_mod = archive(105, 0x3, &[("meshes", gone), ("meshes\\armor", gone)]);
    fs::write(data.join("Mod.bsa"), of_mod).unwrap();
    (some[2], some[3]) = ([false; 2], [false; 2]);
    assert_eq!(missing(), some);
}

#[test]
fn files_that_are_not_deployed_count_first() {
    let folder = Folder::new("over");
    let named = |name: &str, id| {
        Made::new(MASTER | LOCALIZED, &[])
            .race(NORD, "NordRace", false)
            .npc(id, "Bob", NORD, &[link("FULL", 7)])
            .record("KYWD", 0xA00, name, &[])
    };
    folder.plugins(&[
        ("Skyrim.esm", named("Old", 0x900).bytes()),
        ("Gone.esp", skyrim().bytes()),
    ]);
    let data = folder.data();
    // In Atrium's library the names of files say nothing.
    let store = folder.0.join("store");
    fs::create_dir_all(data.join("Strings/more")).unwrap();
    fs::create_dir_all(&store).unwrap();
    fs::write(
        data.join("Strings/skyrim_english.strings"),
        strings(&[(7, "Lydia")]),
    )
    .unwrap();
    fs::write(data.join("Strings/more/Skyrim_German.strings"), "").unwrap();
    fs::write(store.join("1"), named("New", 0x901).bytes()).unwrap();
    fs::write(store.join("2"), strings(&[(7, "Lydie")])).unwrap();
    let place = |name: &str| store.join(name).display().to_string();
    let list = folder.0.join("over.txt");
    let lines = [
        format!("SKYRIM.esm\t{}", place("1")),
        format!("strings\\Skyrim_English.STRINGS\t{}", place("2")),
        "gone.ESP\t".into(),
        "Never.esp\t".into(),
        format!("New/Folder/a.nif\t{}", place("1")),
    ];
    fs::write(&list, lines.join("\r\n")).unwrap();
    let over = Data::over(&data, &list).unwrap();
    let read = |data: &Data| {
        let game = Game::read(data, &folder.list()).unwrap();
        let plugins: Vec<_> = game.plugins.iter().map(|p| p.name.clone()).collect();
        let bob = game.adults().last().unwrap();
        (plugins.join(" "), bob.id, bob.name.clone())
    };
    let deployed = read(&Data::new(&data));
    assert_eq!(deployed.0, "Skyrim.esm Gone.esp");
    assert_eq!(
        read(&over),
        ("SKYRIM.esm".into(), Id(0x901), "Lydie".into())
    );

    let names = |folder: &str| -> Vec<String> {
        let files = over.files(folder).unwrap();
        files.into_iter().map(|(name, _)| name).collect()
    };
    assert_eq!(names(""), ["SKYRIM.esm"]);
    assert_eq!(names("STRINGS"), ["Skyrim_English.STRINGS"]);
    assert_eq!(names("new\\folder"), ["a.nif"]);
    assert_eq!(names("New"), [""; 0]);
    let below = over.files_below("strings").unwrap().into_iter();
    let below: Vec<_> = below.map(|(name, _)| name).collect();
    assert_eq!(
        below,
        ["more/Skyrim_German.strings", "Skyrim_English.STRINGS"]
    );
    assert_eq!(over.files_below("new").unwrap()[0].0, "Folder/a.nif");
    assert!(over.files_below("Nowhere").unwrap().is_empty());
    assert_eq!(over.find("new\\Folder\\A.nif"), Some(store.join("1")));
    assert_eq!(over.find("Gone.esp"), None);
    assert!(Data::new(&data).find("Gone.esp").is_some());

    // Half a list would give a wrong result that nobody notices.
    fs::write(&list, "Gone.esp").unwrap();
    assert!(Data::over(&data, &list).is_err());
    assert!(Data::new(folder.0.join("nowhere")).files("").is_err());
}

#[test]
fn shops_have_the_kind_of_chest_that_stands_there() {
    let vendor = |flags: u32, chest: u32, list: u32, not: u8| {
        let hours = [8, 0, 20, 0, 0, 0, 0, 0, 0, not, 1, 0];
        [
            field("DATA", &flags.to_le_bytes()),
            link("VEND", list),
            link("VENC", chest),
            field("VENV", &hours),
        ]
    };
    let game = skyrim()
        .record("KYWD", 0xA00, "VendorItemClothing", &[])
        .record("KYWD", 0xA01, "VendorItemClutter", &[])
        .record("FLST", 0x910, "Clothes", &[link("LNAM", 0xA00)])
        .record("FLST", 0x911, "Clutter", &[link("LNAM", 0xA01)])
        .record("CONT", 0x920, "TailorChest", &[])
        .record("CONT", 0x921, "TraderChest", &[])
        .record("FACT", 0x930, "Tailor", &vendor(0x4000, 0x940, 0x910, 0))
        .record("FACT", 0x931, "Trader", &vendor(0x4000, 0x941, 0x911, 1))
        // No merchants, and one whose chest is not there.
        .record("FACT", 0x932, "Citizens", &vendor(0, 0x940, 0x910, 0))
        .record("FACT", 0x933, "Gone", &vendor(0x4000, 0x949, 0x910, 0));
    let cells = placed(0x950, &[(0x93F, 0x1), (0x940, 0x920), (0x941, 0x921)]);
    let game = [game.bytes(), cells].concat();
    // A mod has a shop of its own, and changes what the trader sells.
    let more = addon()
        .record("CONT", 0x0100_0801, "NewChest", &[])
        .record(
            "FACT",
            0x0100_0802,
            "New",
            &vendor(0x4000, 0x0100_0803, 0x910, 0),
        )
        .record("FACT", 0x931, "Trader", &vendor(0x4000, 0x941, 0x911, 0));
    let more = [
        more.bytes(),
        placed(0x0100_0804, &[(0x0100_0803, 0x0100_0801)]),
    ]
    .concat();
    let folder = Folder::new("shops");
    let shops = |plugins: &[(&str, Vec<u8>)]| {
        folder.plugins(plugins);
        let shops = folder
            .game()
            .unwrap()
            .shops(&Data::new(folder.data()))
            .unwrap();
        let sells = |shops: &Vec<Shop>| {
            let has = |id| shops.iter().any(|shop| shop.sells(&[Id(id)]));
            (has(0xA00), has(0xA01))
        };
        let all = shops.iter().map(|(chest, all)| (chest.0, sells(all)));
        all.collect::<Vec<_>>()
    };
    let own = [(0x920, (true, false)), (0x921, (true, false))];
    assert_eq!(shops(&[("Skyrim.esm", game.clone())]), own);
    let all = [("Skyrim.esm", game.clone()), ("Mod.esp", more.clone())];
    let both = [own[0], (0x921, (false, true)), (0x0100_0801, (true, false))];
    assert_eq!(shops(&all), both);
    // Cut off anywhere, or with a wrong byte, it says something and does not panic.
    let start = game.len() - 260;
    for at in start..game.len() {
        let mut wrong = game.clone();
        wrong[at] = 0xFF;
        shops(&[("Skyrim.esm", wrong)]);
        shops(&[("Skyrim.esm", game[..at].to_vec())]);
    }
}

/// A later plugin can add somebody to a place, or put them into another one.
#[test]
fn knows_where_people_are_and_whom_they_have_to_do_with() {
    let people = |all: &[(u32, u32)]| {
        let all = all.iter().flat_map(|(npc, place)| [*npc, 0x999, *place]);
        all.flat_map(u32::to_le_bytes).collect::<Vec<_>>()
    };
    let master = Made::new(MASTER, &[])
        .race(NORD, "NordRace", false)
        .race(CHILD, "NordRaceChild", true)
        .record("KYWD", 0x700, "LocTypeInn", &[])
        .record("ASTP", 0x701, "Spouse", &[])
        .record("PACK", 0x702, "WorkAtInn", &[])
        .record("LCTN", 0x710, "Town", &[])
        .record(
            "LCTN",
            0x711,
            "Inn",
            &[
                link("PNAM", 0x710),
                link("KWDA", 0x700),
                field("LCUN", &people(&[(0x900, 0x711), (0x901, 0x711)])),
            ],
        )
        .npc(0x900, "Ann", NORD, &[link("PKID", 0x702)])
        .npc(0x901, "Bob", NORD, &[])
        .npc(0x902, "Tim", CHILD, &[])
        .record("RELA", 0x920, "", &[field("DATA", &relation(0x900, 0x901))])
        .record("RELA", 0x921, "", &[field("DATA", &relation(0x900, 0x902))]);
    let later = Made::new(0, &["Skyrim.esm"]).record(
        "LCTN",
        0x710,
        "Town",
        &[field("ACUN", &people(&[(0x901, 0x710)]))],
    );
    let folder = Folder::new("places");
    folder.plugins(&[("Skyrim.esm", master.bytes()), ("B.esp", later.bytes())]);
    let game = folder.game().unwrap();
    let places = |npc| {
        let all = game.places(Id(npc)).into_iter();
        all.map(|place| &*place.editor_id).collect::<Vec<_>>()
    };
    assert_eq!(places(0x900), ["Inn", "Town"]);
    assert_eq!(places(0x901), ["Town"]);
    assert_eq!(places(0x902), [""; 0]);
    let ann = game.adults().find(|npc| npc.editor_id == "Ann").unwrap();
    let does = game.other(ann.packages[0]).unwrap();
    assert_eq!(does.editor_id, "WorkAtInn");
    // Nothing is said about a child.
    let all: Vec<_> = game.relations(ann.id).collect();
    assert_eq!(all.len(), 1);
    assert_eq!((&*all[0].0.editor_id, all[0].1), ("Bob", "Spouse"));
    assert_eq!(game.relations(Id(0x902)).count(), 1);
}

fn relation(one: u32, other: u32) -> Vec<u8> {
    [one, other, 0, 0x701].map(u32::to_le_bytes).concat()
}
