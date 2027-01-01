//! What a mesh is worn as, so that a window can show a symbol beside it, and which parts of an
//! outfit the user can take off.
use crate::bodies;
use crate::plan::Plan;
use crate::project::{Set, mix};
use std::collections::HashSet;

/// What people have over their clothes, or with them. Nothing else can be taken off here, and no
/// setting changes that: whoever wears it is dressed as before. So "fur", "strap" and "chain" are not
/// here, since some clothes are made of nothing else.
const OUTER: &str = "\
    pouch pouches bag backpack satchel purse belt buckle scarf scarves hood cape cloak \
    mantle shawl collar pauldron spaulder jewelry jewellery jewel necklace pendant amulet \
    medallion earring bracelet ring gem dagger knife knives sheath scabbard quiver arrow \
    holster weapon sword bedroll lantern lamp potion bottle flask book scroll rope horn \
    skull trophy mask hat helmet helm veil circlet crown tiara banner key coin accessory \
    accessories trinket charm badge brooch goggle glasses headband";
/// What covers somebody. A part with one of these words is never offered, whatever else it is.
const COVERS: &str = "\
    top bottom skirt underskirt shirt blouse pant trouser short legging stocking tight \
    dress robe tunic gown kilt bra panty panties thong string gstring underwear \
    undergarment undie under lingerie bikini swimsuit corset bodice loincloth cuirass \
    armor armour vest jacket coat body breast boob nipple butt ass crotch groin pelvis \
    pubic genital vagina penis skin nude naked topless bottomless cloth clothes clothing \
    outfit fabric cover cup";
/// They stand before the name of a part, or behind it.
const AWAY: &str = "no remove removed hide zap delete without disable off toggle";
/// Whoever ticks one of these gets something else and not less.
const OTHER: &str = "with add show unhide keep enable only alt alternative swap replace use on";

/// The parts of a set that can be taken off: the name that BodySlide knows, and the one for a page.
pub fn outer(set: &Set) -> Vec<(&String, String)> {
    let mut seen = HashSet::new();
    let all = set.zaps.iter().filter(|zap| seen.insert(*zap));
    let mut all: Vec<_> = all.filter_map(|zap| Some((zap, name(zap)?))).collect();
    let names: Vec<_> = all.iter().map(|(_, name)| name.clone()).collect();
    for (zap, name) in &mut all {
        // "No Belt" and "Remove Belt" are not the same.
        if names.iter().filter(|other| other == &name).count() > 1 {
            *name = words(zap).join(" ");
        }
    }
    all
}

fn is_in(words: &str, word: &str) -> bool {
    words.split(' ').any(|one| one == word)
}

fn name(zap: &str) -> Option<String> {
    let all = bodies::words(zap);
    let has = |words: &str| {
        let is = |word: &String| is_in(words, word) || is_in(words, word.trim_end_matches('s'));
        all.iter().any(is)
    };
    if !has(OUTER) || has(COVERS) || has(OTHER) || bodies::is_for_children(zap) {
        return None;
    }
    let mut words = words(zap);
    let is_away =
        |word: Option<&String>| word.is_some_and(|word| is_in(AWAY, &word.to_lowercase()));
    while is_away(words.first()) {
        words.remove(0);
    }
    while is_away(words.last()) {
        words.pop();
    }
    let name = words.join(" ");
    let mut rest = name.chars();
    let first = rest.next()?;
    Some(first.to_uppercase().chain(rest).collect())
}

/// "ZapFurCollar" are three words.
fn words(zap: &str) -> Vec<String> {
    let mut words = Vec::<String>::new();
    let mut before = ' ';
    for c in zap.chars() {
        let is_new = !before.is_alphanumeric() || c.is_uppercase() && before.is_lowercase();
        before = c;
        if !c.is_alphanumeric() {
            continue;
        }
        match words.last_mut().filter(|_| !is_new) {
            Some(word) => word.push(c),
            None => words.push(c.into()),
        }
    }
    words
}

/// Leaves these parts out of the sets of a plan. An old answer can name one that is gone.
pub fn take_off(plan: &mut Plan, off: &[(String, String)]) {
    for set in plan.builds.iter_mut().flat_map(|build| &mut build.sets) {
        let is_off = |zap: &str| {
            off.iter()
                .any(|(name, own)| *name == set.name && own == zap)
        };
        let taken = outer(set).into_iter().filter(|(zap, _)| is_off(zap));
        set.off = taken.map(|(zap, _)| zap.clone()).collect();
        for zap in &set.off {
            set.print = mix(set.print, &["off", zap]);
        }
    }
}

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

#[test]
fn only_what_is_over_the_clothes_can_be_taken_off() {
    for (zap, expected) in [
        ("No Hood", "Hood"),
        ("Remove Rear Pouches", "Rear Pouches"),
        ("removeScarf", "Scarf"),
        ("Hide_Knives", "Knives"),
        ("Cape Off", "Cape"),
        ("Belt", "Belt"),
        ("ZapFurCollar", "Fur Collar"),
        ("no jewelry", "Jewelry"),
        ("Glasses", "Glasses"),
        ("No Accessories 2", "Accessories 2"),
    ] {
        assert_eq!(name(zap).as_deref(), Some(expected), "{zap}");
    }
    for zap in [
        "No Skirt",
        "Remove Top",
        "No Panties",
        "RemoveBra",
        "Cape and Dress",
        "Hood + Armor",
        "Fur Bikini",
        "Belt with Loincloth",
        "Nude (Belt)",
        "No Fur",
        "Remove Straps",
        "No Underwear",
        "Body",
        "Add Cape",
        "Alt Hood",
        "Child Hood",
        "Sleeves",
        "Something",
        "No",
        "",
    ] {
        assert_eq!(name(zap), None, "{zap}");
    }
}
