//! What a mesh is worn as, so that a window can show a symbol beside it.

/// The first ones say more: "robehood" is a hood, and "bootsarmor" are boots. Compared with the
/// places that 696 meshes of public mods have in their plugins: "corset" and "bracer" are not here,
/// since most of these are worn over something else.
const WORDS: [(&str, &[&str]); 5] = [
    ("cloak", &["cloak", "cape"]),
    (
        "helmet",
        &["helmet", "helm", "hood", "hat", "cowl", "mask", "headgear"],
    ),
    ("gloves", &["glove", "gauntlet", "mitten", "hands"]),
    (
        "boots",
        &[
            "boot", "shoe", "sandal", "heels", "slipper", "sneaker", "feet",
        ],
    ),
    (
        "body",
        &[
            "cuirass", "robe", "dress", "outfit", "torso", "body", "armor", "armour", "clothes",
            "tunic", "shirt",
        ],
    ),
];

/// Nothing if it is not certain. The name of the file says it best, then the one of the set.
pub fn part(mesh: &str, set: &str) -> Option<&'static str> {
    let mesh = mesh.to_lowercase();
    let file = mesh.rsplit('\\').next().unwrap_or_default();
    // Those of the body itself are no clothes.
    if file.contains("malehands") || file.contains("malefeet") {
        return None;
    }
    // "Fox Armor Belt" is no armour, so the name of a set does not tell that.
    in_name(file).or_else(|| in_name(&set.to_lowercase()).filter(|part| *part != "body"))
}

fn in_name(name: &str) -> Option<&'static str> {
    // Not in "cuirassnocape" and "Robe (no hood)".
    let without = |at| name[..at].trim_end_matches([' ', '_', '-']).ends_with("no");
    let has = |word: &&str| name.match_indices(*word).any(|(at, _)| !without(at));
    let mut found = WORDS.iter().filter(|(_, words)| words.iter().any(has));
    found.next().map(|(part, _)| *part)
}

#[test]
fn a_mesh_says_how_it_is_worn() {
    let of = |mesh: &str, set: &str| part(&format!("meshes\\armor\\boots\\{mesh}"), set);
    for (mesh, expected) in [
        ("CuirassLightF", "body"),
        ("1stPersonGauntletsF", "gloves"),
        ("bootsm", "boots"),
        ("robehood", "helmet"),
        ("scoutcapesnow", "cloak"),
        ("cuirassnocapem", "body"),
        ("robe_no_hood", "body"),
        ("cottonfeet1", "boots"),
    ] {
        assert_eq!(of(mesh, "Something"), Some(expected), "{mesh}");
    }
    assert_eq!(of("m01", "Fox - Shoes 3BA"), Some("boots"));
    // The file is the one that counts.
    assert_eq!(of("gloves", "Fox Boots and Gloves"), Some("gloves"));
    for (mesh, set) in [
        ("belt", "Fox Armor Belt"),
        ("vanguard", "Vanguard"),
        ("femalehands", "CBBE Hands"),
        ("femalefeet", "CBBE Body Feet"),
        ("m01", "Fox (no cloak)"),
    ] {
        assert_eq!(of(mesh, set), None, "{mesh}");
    }
}
