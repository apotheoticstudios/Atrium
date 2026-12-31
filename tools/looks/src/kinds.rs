//! Which kind of shape, skin or tattoo something is, from the largest kind to the smallest, and for whom
//! a mod made it. No mod says that in a field, so names, files and the drawing itself have to tell.
use crate::paints::{Area, Paints, Parts};
use crate::pictures::is_private;
use shared::bodies;
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

/// Like `["tattoos", "back", "dragons"]`. A page and the rules join them with a `/`, and `name_of` has the
/// words for the user.
pub type Kind = Vec<&'static str>;

const PLACES: [&str; 9] = [
    "face", "neck", "chest", "belly", "back", "arms", "hands", "legs", "feet",
];
/// On several places, or nobody can tell where.
const BODY: &str = "body";

/// All kinds of shapes, of skins and of tattoos, in the order of a page.
pub fn all() -> [Vec<String>; 3] {
    let own = |all: &[&str]| {
        all.iter()
            .map(|kind| (*kind).to_owned())
            .collect::<Vec<_>>()
    };
    let mut paints = own(&["tattoos"]);
    for place in PLACES.into_iter().chain([BODY]) {
        let place = format!("tattoos/{place}");
        paints.push(place.clone());
        paints.extend(STYLES.iter().map(|(style, _)| format!("{place}/{style}")));
    }
    for (kind, _) in TYPES.iter().chain([&(PRIVATE, "")]) {
        paints.push((*kind).into());
        if *kind == "makeup" {
            paints.extend(MAKEUP.iter().map(|(what, _)| format!("makeup/{what}")));
        } else if HAS_PLACES.contains(kind) {
            let places = PLACES.into_iter().chain([BODY]);
            paints.extend(places.map(|place| format!("{kind}/{place}")));
        }
    }
    let shapes = [
        "slim",
        "slim/petite",
        "slim/slender",
        "average",
        "athletic",
        "athletic/toned",
        "athletic/muscular",
        "curvy",
        "curvy/very-curvy",
        "heavy",
        "heavy/chubby",
        "heavy/very-heavy",
        OTHER,
    ];
    let skins = [
        "light",
        "medium",
        "dark",
        "khajiit",
        "argonians",
        "vampires",
        OTHER,
    ];
    [own(&shapes), own(&skins), paints]
}

/// The kind with this ID, if there is one.
pub fn known(id: &str) -> Option<Kind> {
    static ALL: OnceLock<HashMap<String, Kind>> = OnceLock::new();
    let all = ALL.get_or_init(|| {
        let all = all().into_iter().flatten();
        all.map(|id| (id.clone(), id.leak().split('/').collect()))
            .collect()
    });
    all.get(id).cloned()
}

/// What the user reads for one part of a kind. `war-paint` is "War paint", and only a few need more.
pub fn name_of(part: &str) -> String {
    let longer = [
        ("scars", "Scars and marks"),
        ("dirt", "Dirt and blood"),
        ("demons", "Demons and skulls"),
        ("plants", "Flowers and plants"),
        ("nordic", "Nordic and tribal"),
        ("magic", "Runes and magic"),
        ("stars", "Hearts, stars and moons"),
        ("faith", "Faith and emblems"),
    ];
    if let Some((_, name)) = longer.iter().find(|(id, _)| *id == part) {
        return (*name).into();
    }
    let mut name = part.replace('-', " ");
    if let Some(first) = name.get(..1).map(str::to_uppercase) {
        name.replace_range(..1, &first);
    }
    name
}

/// A kind, and what decided it, so that somebody can find out why it is wrong.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Told {
    pub kind: Kind,
    pub by: Vec<&'static str>,
}

impl Told {
    fn new(kind: &'static str, by: &'static str) -> Self {
        let kind = kind.split('/').collect();
        #[rustfmt::skip]
        return Self { kind, by: vec![by] };
    }

    /// Without a kind that somebody could name.
    pub fn nothing() -> Self {
        #[rustfmt::skip]
        return Self { kind: vec![OTHER], by: Vec::new() };
    }

    fn add(&mut self, part: &'static str, by: &'static str) {
        self.kind.push(part);
        if !self.by.contains(&by) {
            self.by.push(by);
        }
    }
}
/// With a comma between them.
type Words = &'static str;

/// Each word of a text once, in lower case and without numbers at its end, and the text in which only spaces
/// are between them. `ravenback` also counts as two words.
pub struct Said {
    words: HashSet<String>,
    text: String,
}

impl Said {
    pub fn by(text: &str) -> Self {
        const PLACES: [&str; 14] = [
            "arm", "back", "belly", "butt", "calf", "chest", "face", "foot", "hand", "hip", "knee",
            "leg", "neck", "thigh",
        ];
        // "Charm" has no arm.
        const REST: usize = 4;
        let mut words = HashSet::new();
        for word in bodies::words(text) {
            let word = word.trim_end_matches(|c: char| c.is_ascii_digit());
            let end = |place: &str| Some((word.strip_suffix(place)?.to_owned(), place.to_owned()));
            let parts = PLACES.into_iter().find_map(end);
            if let Some((rest, place)) = parts.filter(|(rest, _)| rest.len() >= REST) {
                words.extend([rest, place]);
            }
            words.insert(word.to_owned());
        }
        words.remove("");
        let letter = |c: char| !c.is_alphanumeric();
        Self {
            words,
            text: text.to_lowercase().replace(letter, " "),
        }
    }

    /// Long ones also count inside of others, since many files are named like `butterflyhand`.
    pub fn has(&self, word: &str) -> bool {
        const LONG: usize = 6;
        if word.len() >= LONG || word.contains(' ') {
            return self.text.contains(word);
        }
        let more = |one: &String| one.strip_suffix('s') == Some(word);
        self.words.contains(word) || self.words.iter().any(more)
    }

    pub fn any(&self, words: Words) -> bool {
        words.split(", ").any(|word| self.has(word))
    }

    /// The first kind that one of these texts names. An earlier text says more than a later one.
    fn first(all: &[Self], kinds: &[(&'static str, Words)]) -> Option<&'static str> {
        Self::first_of(all, kinds).map(|(kind, _)| kind)
    }

    /// With the place of the text that says it.
    fn first_of(all: &[Self], kinds: &[(&'static str, Words)]) -> Option<(&'static str, usize)> {
        let named = |(at, said): (usize, &Self)| {
            let kind = kinds.iter().find(|(_, words)| said.any(words));
            kind.map(|(kind, _)| (*kind, at))
        };
        all.iter().enumerate().find_map(named)
    }
}

/// Nobody else should have it.
pub const CREATURES: &str = "is for creatures";

/// Why something is in no list, if it is nothing that somebody should have.
pub fn is_no_look(name: &str) -> Option<&'static str> {
    const TESTS: Words = "test, debug, reference, template, dummy, placeholder, example, uv, uvmap, zeroed, \
             do not use, wip";
    // Shapes for meshes that no human has.
    const OF_CREATURES: Words = "hagraven, draugr, troll, spriggan, werewolf body, werewolves, werebear, \
             vampire lord, vampirelord, giantess, riekling, skeleton body, dragon priest, \
             creature, monster, gargoyle, lurker, seeker, chaurus, atronach";
    let said = Said::by(name);
    let kinds = [("is only for tests", TESTS), (CREATURES, OF_CREATURES)];
    Said::first(&[said], &kinds)
}

/// The same for tattoos, which can also be what other mods show for a moment.
pub fn is_no_paint(name: &str, texture: &str) -> Option<&'static str> {
    const EMPTY: Words = "empty, blank, none, nothing, clear, transparent, default";
    const EFFECTS: Words = "cum, semen, sperm, sweat, sweaty, wet, wetness, tears, drool, saliva, milk, fluid, \
             lactation, creampie, squirt, oiled";
    let file = file_of(texture);
    let kinds = [
        ("has nothing on it", EMPTY),
        ("is an effect of another mod", EFFECTS),
    ];
    let said = [Said::by(name), Said::by(file)];
    is_no_look(name)
        .or_else(|| is_no_look(file))
        .or_else(|| Said::first(&said, &kinds))
}

/// What the texts are, in their order.
const TEXTS: [&str; 4] = ["its name", "its file", "its folder", "its mod"];

/// The name first, since it says what somebody meant. Then the sliders for muscles, which do not make a body
/// much larger, then how large it is, then all other sliders, and last its file.
pub fn of_shape(name: &str, file: &str, sliders: &[(String, f32)], build: Option<Build>) -> Told {
    const BUILDS: &[(&str, Words)] = &[
        ("slim/petite", "petite, tiny, small"),
        (
            "slim/slender",
            "slim, slender, skinny, thin, light, lithe, svelte, lean",
        ),
        (
            "athletic/muscular",
            "muscle, muscular, bodybuilder, ripped, buff, amazon, strong, warrior, barbarian, \
             brute",
        ),
        (
            "athletic/toned",
            "athletic, athlete, fit, fitness, toned, sporty, runner",
        ),
        ("heavy/very-heavy", "obese, ssbbw, fat, massive"),
        (
            "heavy/chubby",
            "chubby, bbw, heavy, plump, stout, overweight, big belly",
        ),
        ("curvy/very-curvy", "bimbo, thicc, extreme, ultra"),
        (
            "curvy",
            "curvy, curves, curvaceous, voluptuous, hourglass, thick, busty, buxom, bombshell, \
             milf",
        ),
        (
            "average",
            "average, natural, normal, ordinary, realistic, regular, vanilla, common, balanced, \
             casual, modest, standard",
        ),
    ];
    let named = |name: &str| Said::first(&[Said::by(name)], BUILDS);
    if let Some(kind) = named(name) {
        return Told::new(kind, TEXTS[0]);
    }
    if let Some(kind) = of_muscles(sliders) {
        return Told::new(kind, "its sliders");
    }
    if let Some(build) = build {
        return Told::new(build.kind(), "its size");
    }
    if let Some(kind) = of_sliders(sliders) {
        return Told::new(kind, "its sliders");
    }
    named(file).map_or_else(Told::nothing, |kind| Told::new(kind, TEXTS[1]))
}

/// How far all sliders with these words in their names are up together, where one is 100 at most.
fn sum(sliders: &[(String, f32)], words: &[&str]) -> f32 {
    let sliders = sliders.iter().filter(|(name, _)| {
        let name = name.to_lowercase();
        words.iter().any(|word| name.starts_with(word))
    });
    sliders.map(|(_, value)| value.clamp(-100., 100.)).sum()
}

fn of_muscles(sliders: &[(String, f32)]) -> Option<&'static str> {
    match sum(sliders, &["muscle"]) {
        much if much >= 450. => Some("athletic/muscular"),
        much if much >= 200. => Some("athletic/toned"),
        _ => None,
    }
}

/// CBBE, 3BA and TBD call their sliders like this. Others get no kind by it.
fn of_sliders(sliders: &[(String, f32)]) -> Option<&'static str> {
    let of = |words: &[&str]| sum(sliders, words);
    let soft = of(&["chubby"]);
    // What is only another form of these is not more of them.
    let full: Vec<_> = sliders
        .iter()
        .filter(|(name, _)| {
            const FULL: [&str; 12] = [
                "breasts",
                "doublemelon",
                "butt",
                "bigbutt",
                "applecheeks",
                "roundass",
                "chubbybutt",
                "hips",
                "thighs",
                "7b upper",
                "7b lower",
                "7b oppai high",
            ];
            FULL.contains(&&*name.to_lowercase())
        })
        .cloned()
        .collect();
    // Those of 7B change half of the body each.
    let full = sum(&full, &[""]) + sum(&full, &["7b"]);
    let thin = of(&["breastssmall", "slimthighs", "legsthin", "hipnarrow"]);
    if soft + full == 0. && thin == 0. {
        return None;
    }
    Some(match full {
        _ if soft >= 200. && of(&["chubbywaist"]) >= 50. => "heavy/chubby",
        full if full >= 400. => "curvy/very-curvy",
        full if full >= 170. => "curvy",
        full if full < 60. && thin >= 30. => "slim/slender",
        _ => "average",
    })
}

/// What cannot be told. A page has these last.
pub const OTHER: &str = "other";

/// How much more or less a shape is than the body as it is built, in percent.
#[derive(Clone, Copy, Debug)]
pub struct Build {
    /// All of the body.
    pub size: i32,
    pub waist: i32,
    /// The wider one of chest and hips. Of a man only the chest.
    pub curves: i32,
    pub is_man: bool,
}

impl Build {
    fn kind(self) -> &'static str {
        // A broad chest above a narrow waist is strong, also if all of him is large.
        // shortcut: chosen without real shapes for men. Compare with some of HIMBO once they are there.
        match self.curves - self.waist {
            more if self.is_man && more >= 16 => return "athletic/muscular",
            more if self.is_man && more >= 7 && self.waist < 14 => return "athletic/toned",
            _ => {}
        }
        // Rounder than the waist grows is curvy, and all of it rounder is heavy.
        match self.curves - self.waist {
            _ if self.waist >= 14 => "heavy/chubby",
            more if more >= 22 => "curvy/very-curvy",
            more if more >= 9 => "curvy",
            _ if self.size <= -10 => "slim/petite",
            _ if self.size <= -4 => "slim/slender",
            _ => "average",
        }
    }
}

/// The tags of a shape beside its kind.
pub const SIZES: [&str; 3] = ["small", "medium-size", "large"];

impl Build {
    pub fn size(self) -> &'static str {
        SIZES[match self.size {
            ..=-6 => 0,
            6.. => 2,
            _ => 1,
        }]
    }
}

/// Of a skin, by its colour in the game, like `#e2b59e`.
pub fn of_colour(colour: &str) -> Option<&'static str> {
    let part = |at| u8::from_str_radix(colour.get(at..at + 2)?, 16).ok();
    let [red, green, blue] = [part(1)?, part(3)?, part(5)?].map(f32::from);
    Some(match 0.3 * red + 0.59 * green + 0.11 * blue {
        light if light >= 185. => "light",
        light if light >= 150. => "medium",
        _ => "dark",
    })
}

/// How a page calls a tattoo. Their names are for the menu of RaceMenu: "LyruRavenArm", "[ST02] 07_Hand_Buta".
/// In the order of the paints. Two that would be the same keep their names.
pub fn labels(paints: &Paints) -> Vec<String> {
    let words = |name: &str| -> Vec<String> {
        // The mark of a pack in front.
        let name = match name.strip_prefix('[').and_then(|name| name.split_once(']')) {
            Some((_, rest)) if !rest.trim().is_empty() => rest,
            _ => name,
        };
        let mut all = vec![String::new()];
        let mut letters = name.chars().peekable();
        let mut before = ' ';
        while let Some(c) = letters.next() {
            let last = letters.peek().is_some_and(|next| next.is_lowercase());
            let is_new =
                c.is_uppercase() && (before.is_lowercase() || before.is_uppercase() && last);
            if is_new || c == '_' || c.is_whitespace() {
                all.push(String::new());
            }
            if c != '_' && !c.is_whitespace() {
                all.last_mut().expect("there is one").push(c);
            }
            before = c;
        }
        all.retain(|word| !word.is_empty());
        all
    };
    let folder = |parts: &Parts| {
        let path = parts.first().map_or("", |(_, path)| path);
        path.rsplit_once('\\')
            .map_or(String::new(), |(folder, _)| folder.into())
    };
    let all: Vec<_> = paints
        .iter()
        .map(|(name, parts)| (words(name), folder(parts)))
        .collect();
    // What all of a pack begin with is its name, and no part of theirs.
    const PACK: usize = 5;
    let mut firsts: HashMap<&str, (usize, HashMap<&str, usize>)> = HashMap::new();
    for (words, folder) in &all {
        let (count, same) = firsts.entry(folder).or_default();
        *count += 1;
        if let [first, _, ..] = &words[..] {
            *same.entry(first).or_default() += 1;
        }
    }
    let label = |(words, folder): &(Vec<String>, String)| {
        let (count, same) = &firsts[&**folder];
        let same = words.first().and_then(|first| same.get(&**first));
        // One or two are often written in another way.
        let is_pack = words.len() > 1 && *count >= PACK && same.is_some_and(|n| n * 5 >= count * 4);
        let rest = &words[usize::from(is_pack)..];
        // The number of a pack in front, if there is more.
        let is_number = |word: &String| word.chars().all(|c| c.is_ascii_digit());
        let start = usize::from(rest.len() > 1 && is_number(&rest[0]));
        let mut label = rest[start..].join(" ");
        if let Some(first) = label.get(..1).map(str::to_uppercase) {
            label.replace_range(..1, &first);
        }
        label
    };
    let labels: Vec<_> = all.iter().map(label).collect();
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for label in &labels {
        *counts.entry(label).or_default() += 1;
    }
    let names = paints.keys().zip(&labels);
    let is_one = |label: &str| !label.is_empty() && counts[label] == 1;
    names
        .map(|(name, label)| {
            if is_one(label) {
                label.clone()
            } else {
                name.trim().into()
            }
        })
        .collect()
}

/// Those that are not simply tattoos.
const TYPES: &[(&str, Words)] = &[
    (
        "body-hair",
        "pubic, pube, bush, chest hair, body hair, armpit, happy trail",
    ),
    (
        "makeup",
        "makeup, make up, eyeliner, eye liner, eyeshadow, eye shadow, lipstick, lips, blush, \
             mascara, eyelash, contour, highlight, cosmetic",
    ),
    (
        "war-paint",
        "warpaint, war paint, facepaint, face paint, woad, pict",
    ),
    ("nails", "nail, nailpolish, toenail, manicure"),
    (
        "scars",
        "scar, scarred, freckle, mole, birthmark, beauty mark, vitiligo, burn, stretch mark, \
             stretchmark, wrinkle, vein, pox, tan line, tanline",
    ),
    (
        "dirt",
        "dirt, dirty, mud, muddy, grime, soot, filth, blood, bloody, bruise, wound, gore",
    ),
];
const PRIVATE: &str = "private";
/// Beside the tattoos.
const HAS_PLACES: [&str; 3] = ["war-paint", "scars", "dirt"];
const MAKEUP: &[(&str, Words)] = &[
    ("eyeliner", "eyeliner, eye liner, mascara, eyelash"),
    ("eyeshadow", "eyeshadow, eye shadow"),
    ("lips", "lips, lipstick, lip"),
    ("blush", "blush"),
    ("contours", "contour, highlight"),
];

/// `home` is the file of its mod that has it. `seen` is where the drawing is on the body, if that could be
/// measured.
pub fn of_paint(
    name: &str,
    parts: &[(Area, String)],
    home: &str,
    seen: Option<&'static str>,
) -> Told {
    let texture = parts.first().map_or("", |(_, texture)| texture);
    let (folder, file) = texture.rsplit_once('\\').unwrap_or(("", texture));
    let folder = folder.rsplit('\\').next().unwrap_or("");
    // The folder of a pack often says what all of it is, and its mod too.
    let said = [name, file, folder, file_of(home)].map(Said::by);
    let mut told = match Said::first_of(&said, TYPES) {
        Some((kind, at)) => Told::new(kind, TEXTS[at]),
        None if is_private(name) => return Told::new(PRIVATE, TEXTS[0]),
        None if is_private(texture) => return Told::new(PRIVATE, TEXTS[1]),
        // Nothing else is what most of them are.
        None => Told {
            kind: vec!["tattoos"],
            by: Vec::new(),
        },
    };
    let kind = told.kind[0];
    if kind == "makeup" {
        if let Some((what, at)) = Said::first_of(&said, MAKEUP) {
            told.add(what, TEXTS[at]);
        }
    } else if kind == "tattoos" || HAS_PLACES.contains(&kind) {
        let (place, by) = place_of(&said[..2], parts, seen);
        told.add(place, by);
        if kind == "tattoos"
            && let Some((style, at)) = Said::first_of(&said[..2], STYLES)
        {
            told.add(style, TEXTS[at]);
        }
    }
    told
}

const STYLES: &[(&str, Words)] = &[
    ("dragons", "dragon, dovah, dovahkiin, alduin, wyrm"),
    (
        "demons",
        "demon, devil, succubus, incubus, skull, skeleton, bone, death, reaper, daedra, \
             daedric, vampire, undead, curse",
    ),
    (
        "plants",
        "flower, floral, rose, lotus, vine, lily, fleur, leaf, leaves, tree, blossom, \
             sakura, ivy, thorn, nature, petal, orchid, daisy",
    ),
    (
        "animals",
        "animal, wolf, werewolf, raven, crow, bird, butterfly, bunny, rabbit, snake, \
             serpent, spider, fox, cat, bear, eagle, hawk, owl, deer, stag, lion, tiger, fish, \
             koi, manta, octopus, kraken, scorpion, horse, paw, moth, swallow, phoenix, feather",
    ),
    (
        "nordic",
        "nord, nordic, norse, viking, celtic, tribal, knot, maori, polynesian, totem, shaman",
    ),
    (
        "magic",
        "rune, runic, magic, mage, arcane, warlock, wizard, witch, sigil, glyph, pentagram, \
             occult, spell, all seeing eye, allseeingeye, third eye, apocrypha",
    ),
    ("stars", "heart, star, moon, sun"),
    (
        "faith",
        "dibella, mara, talos, hircine, paladin, divine, cross, angel, holy, emblem, crest, \
             thalmor, banner, sign, guild",
    ),
    (
        "writing",
        "letter, text, kanji, script, writing, quote, word",
    ),
    (
        "patterns",
        "pattern, line, stripe, dot, geometric, mandala, henna, lace, ornament, band",
    ),
];

/// On the body the name counts before what was measured, since it says what somebody meant.
fn place_of(
    said: &[Said],
    parts: &[(Area, String)],
    seen: Option<&'static str>,
) -> (&'static str, &'static str) {
    const NECK: (&str, Words) = ("neck", "neck, throat, collar");
    const ON_BODY: &[(&str, Words)] = &[
        NECK,
        (
            "chest",
            "chest, breast, boob, sternum, cleavage, pec, front",
        ),
        (
            "belly",
            "belly, stomach, womb, abdomen, navel, waist, tummy",
        ),
        ("back", "back, spine, tramp"),
        (
            "arms",
            "arm, forearm, shoulder, sleeve, bicep, wrist, elbow",
        ),
        ("legs", "leg, thigh, calf, knee, ankle, butt, hip"),
    ];
    const AREA: &str = "its place in RaceMenu";
    if parts.len() > 1 {
        return (BODY, AREA);
    }
    match parts.first().map(|(area, _)| area) {
        Some(Area::Hands) => ("hands", AREA),
        Some(Area::Feet) => ("feet", AREA),
        // RaceMenu counts the neck to it, since both are one mesh.
        Some(Area::Face) => match Said::first_of(said, &[NECK]) {
            Some((neck, at)) => (neck, TEXTS[at]),
            None => ("face", AREA),
        },
        Some(Area::Body) | None => {
            for (said, by) in said.iter().zip(TEXTS) {
                let mut named = ON_BODY.iter().filter(|(_, words)| said.any(words));
                match (named.next(), named.next()) {
                    (Some(_), Some(_)) => return (BODY, by),
                    (Some((place, _)), None) => return (place, by),
                    _ => (),
                }
            }
            seen.map_or((BODY, AREA), |place| (place, "the drawing"))
        }
    }
}

pub fn file_of(path: &str) -> &str {
    let file = path.rsplit(['\\', '/']).next().unwrap_or(path);
    file.rsplit_once('.').map_or(file, |(name, _)| name)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paint(area: Area, name: &str, file: &str) -> String {
        let path = format!("textures\\actors\\character\\overlays\\{file}");
        of_paint(name, &[(area, path)], "", None).kind.join("/")
    }

    #[test]
    fn tattoos_have_a_type_a_place_and_a_style() {
        use Area::{Body, Face, Hands};
        for (area, name, kind) in [
            (Body, "DragonBack", "tattoos/back/dragons"),
            (Body, "[ST02] 08_Left arm Nokker", "tattoos/arms"),
            (Body, "butterflythigh2", "tattoos/legs/animals"),
            (Body, "ChestHipLeg_Pattern", "tattoos/body/patterns"),
            (
                Hands,
                "Rose for the back of the hand",
                "tattoos/hands/plants",
            ),
            (Face, "Neck_Tribal", "tattoos/neck/nordic"),
            (Face, "Warpaint 04", "war-paint/face"),
            (Face, "FMS EyeShadow Lid 01", "makeup/eyeshadow"),
            (Face, "Red Lipstick", "makeup/lips"),
            (Body, "Scars 3", "scars/body"),
            (Hands, "Nails Black", "nails"),
            (Body, "Trimmed Pubic 2", "body-hair"),
            // Neither about blood nor about a cat.
            (Body, "BloodborneArm", "tattoos/arms"),
            (Body, "Catalogue", "tattoos/body"),
        ] {
            assert_eq!(paint(area, name, "one.dds"), kind, "{name}");
        }
        // The name says nothing, so its file does, and then its folder.
        assert_eq!(
            paint(Face, "Number 4", "eyeliner\\bold.dds"),
            "makeup/eyeliner"
        );
        assert_eq!(
            paint(Body, "Number 4", "pack\\ravenback.dds"),
            "tattoos/back/animals"
        );
        let seen = [(Body, "textures\\tattoo7.dds".to_owned())];
        let told = of_paint("Tattoo 7", &seen, "warpaints of a clan.esp", Some("back"));
        assert_eq!(told.kind.join("/"), "war-paint/back");
        assert_eq!(told.by, ["its mod", "the drawing"]);
        let set = [(Body, "a.dds".into()), (Hands, "b.dds".into())];
        let told = of_paint("Set", &set, "", None);
        assert_eq!(told.kind, ["tattoos", "body"]);
        assert_eq!(told.by, ["its place in RaceMenu"]);
    }

    #[test]
    fn shapes_have_a_build() {
        let build = |size, waist, curves| {
            Some(Build {
                size,
                waist,
                curves,
                is_man: false,
            })
        };
        for (name, build, kind) in [
            ("OWBody - Petite", None, "slim/petite"),
            ("HIMBO Muscular", None, "athletic/muscular"),
            ("Natural Curvy Body", None, "curvy"),
            ("Chubby", build(-20, 0, 0), "heavy/chubby"),
            ("Diamond", build(0, 1, 2), "average"),
            ("Diamond", build(-12, -5, -6), "slim/petite"),
            ("Diamond", build(9, 2, 15), "curvy"),
            ("Diamond", build(25, 5, 40), "curvy/very-curvy"),
            ("Diamond", build(30, 25, 40), "heavy/chubby"),
            ("Diamond", None, "other"),
        ] {
            let told = of_shape(name, "", &[], build);
            assert_eq!(told.kind.join("/"), kind, "{name} {build:?}");
        }
    }

    #[test]
    fn a_man_with_a_broad_chest_is_not_curvy() {
        for (size, waist, curves, kind) in [
            (12, 2, 20, "athletic/muscular"),
            (30, 15, 35, "athletic/muscular"),
            (5, 0, 8, "athletic/toned"),
            (20, 18, 26, "heavy/chubby"),
            (25, 30, 20, "heavy/chubby"),
            (-6, -5, -4, "slim/slender"),
            (1, 1, 3, "average"),
        ] {
            let is_man = true;
            #[rustfmt::skip]
            let build = Build { size, waist, curves, is_man };
            assert_eq!(build.kind(), kind, "{build:?}");
        }
    }

    #[test]
    fn sliders_say_it_if_nothing_else_does() {
        let of = |sliders: &[(&str, f32)], build, file| {
            let sliders = sliders.iter();
            let sliders: Vec<_> = sliders.map(|(name, up)| ((*name).into(), *up)).collect();
            let told = of_shape("Diamond", file, &sliders, build);
            (told.kind.join("/"), told.by.concat())
        };
        let muscles = [
            ("MuscleAbs", 100.),
            ("MuscleArms", 80.),
            ("MuscleLegs", 60.),
        ];
        let small = Build {
            size: -12,
            waist: 0,
            curves: 0,
            is_man: false,
        };
        for (sliders, build, file, kind, by) in [
            // How large it is does not say this.
            (
                &muscles[..],
                Some(small),
                "",
                "athletic/toned",
                "its sliders",
            ),
            (
                &[("Breasts", 80.), ("Butt", 95.)],
                None,
                "Slim",
                "curvy",
                "its sliders",
            ),
            (
                &[("Breasts", 80.), ("Butt", 95.)],
                Some(small),
                "",
                "slim/petite",
                "its size",
            ),
            (
                &[("7B Upper", 70.), ("7B Lower", 70.)],
                None,
                "",
                "curvy",
                "its sliders",
            ),
            (
                &[("SlimThighs", 40.)],
                None,
                "",
                "slim/slender",
                "its sliders",
            ),
            (
                &[
                    ("ChubbyWaist", 70.),
                    ("ChubbyArms", 90.),
                    ("ChubbyButt", 50.),
                ],
                None,
                "",
                "heavy/chubby",
                "its sliders",
            ),
            (
                &[("Something", 80.)],
                None,
                "Slim ones",
                "slim/slender",
                "its file",
            ),
            (&[("Something", 80.)], None, "", "other", ""),
        ] {
            let expected = (kind.to_owned(), by.to_owned());
            assert_eq!(of(sliders, build, file), expected, "{sliders:?}");
        }
    }

    #[test]
    fn each_kind_has_an_id_and_a_name() {
        let all = all();
        let ids: Vec<_> = all.iter().flatten().collect();
        assert_eq!(ids.iter().collect::<HashSet<_>>().len(), ids.len() - 1);
        // Only shapes and skins can both be something else.
        for id in ids {
            assert_eq!(known(id).unwrap().join("/"), *id);
            assert!(
                id.chars()
                    .all(|c| c.is_ascii_lowercase() || "-/".contains(c)),
                "{id}"
            );
        }
        assert!(known("tattoos/dragons").is_none() && known("Slim").is_none());
        let words = ["war-paint", "back", "scars"].map(name_of);
        assert_eq!(words, ["War paint", "Back", "Scars and marks"]);
    }

    #[test]
    fn what_nobody_should_have_is_known() {
        for (name, why) in [
            ("Zeroed Sliders", Some("is only for tests")),
            ("3BA Reference", Some("is only for tests")),
            ("Hagraven Body", Some("is for creatures")),
            ("Greatest", None),
            ("curvy", None),
        ] {
            assert_eq!(is_no_look(name), why, "{name}");
        }
        for (name, file, why) in [
            ("Empty", "overlays\\a.dds", Some("has nothing on it")),
            ("Body 1", "overlays\\default.dds", Some("has nothing on it")),
            (
                "Sweat 2",
                "overlays\\a.dds",
                Some("is an effect of another mod"),
            ),
            ("Document", "overlays\\cumulus.dds", None),
        ] {
            assert_eq!(is_no_paint(name, file), why, "{name}");
        }
    }
}
