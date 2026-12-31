//! Which kind of shape, skin or tattoo something is, from the largest kind to the smallest, and for whom
//! a mod made it. No mod says that in a field, so names, files and the drawing itself have to tell.
use crate::paints::{Area, Paints, Parts};
use crate::pictures::is_private;
use shared::bodies;
use std::collections::{HashMap, HashSet};

/// Like `["Tattoos", "Back", "Dragons"]`. A page and the rules join them with a `/`.
pub type Kind = Vec<&'static str>;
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
        let named = |said: &Self| kinds.iter().find(|(_, words)| said.any(words));
        all.iter().find_map(named).map(|(kind, _)| *kind)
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

/// Names first. What they do not say, the size does: how much more room the body takes, in percent.
pub fn of_shape(name: &str, build: Option<Build>) -> Kind {
    const BUILDS: &[(&str, Words)] = &[
        ("Slim/Petite", "petite, tiny, small"),
        (
            "Slim/Slender",
            "slim, slender, skinny, thin, light, lithe, svelte, lean",
        ),
        (
            "Athletic/Muscular",
            "muscle, muscular, bodybuilder, ripped, buff, amazon, strong, warrior, barbarian, \
             brute",
        ),
        (
            "Athletic/Toned",
            "athletic, athlete, fit, fitness, toned, sporty, runner",
        ),
        ("Heavy/Very heavy", "obese, ssbbw, fat, massive"),
        (
            "Heavy/Chubby",
            "chubby, bbw, heavy, plump, stout, overweight, big belly",
        ),
        ("Curvy/Very curvy", "bimbo, thicc, extreme, ultra"),
        (
            "Curvy",
            "curvy, curves, curvaceous, voluptuous, hourglass, thick, busty, buxom, bombshell, \
             milf",
        ),
        (
            "Average",
            "average, natural, normal, ordinary, realistic, regular, vanilla, common, balanced, \
             casual, modest, standard",
        ),
    ];
    let named = Said::first(&[Said::by(name)], BUILDS);
    let kind = named.or_else(|| build.map(Build::kind));
    kind.map_or(vec![OTHER], |kind| kind.split('/').collect())
}

/// What cannot be told. A page has these last.
pub const OTHER: &str = "Other";

/// How much more or less a shape is than the body as it is built, in percent.
#[derive(Clone, Copy, Debug)]
pub struct Build {
    /// All of the body.
    pub size: i32,
    pub waist: i32,
    /// The wider one of chest and hips.
    pub curves: i32,
}

impl Build {
    fn kind(self) -> &'static str {
        // Rounder than the waist grows is curvy, and all of it rounder is heavy.
        match self.curves - self.waist {
            _ if self.waist >= 14 => "Heavy/Chubby",
            more if more >= 22 => "Curvy/Very curvy",
            more if more >= 9 => "Curvy",
            _ if self.size <= -10 => "Slim/Petite",
            _ if self.size <= -4 => "Slim/Slender",
            _ => "Average",
        }
    }
}

/// Of a skin, by its colour in the game, like `#e2b59e`.
pub fn of_colour(colour: &str) -> Option<&'static str> {
    let part = |at| u8::from_str_radix(colour.get(at..at + 2)?, 16).ok();
    let [red, green, blue] = [part(1)?, part(3)?, part(5)?].map(f32::from);
    Some(match 0.3 * red + 0.59 * green + 0.11 * blue {
        light if light >= 185. => "Light",
        light if light >= 150. => "Medium",
        _ => "Dark",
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
    let mut firsts: HashMap<&str, (usize, Option<&str>)> = HashMap::new();
    for (words, folder) in &all {
        let first = words
            .first()
            .filter(|_| words.len() > 1)
            .map(|word| &**word);
        let (count, same) = firsts.entry(folder).or_insert((0, first));
        *count += 1;
        if *same != first {
            *same = None;
        }
    }
    let label = |(words, folder): &(Vec<String>, String)| {
        let is_pack = matches!(firsts[&**folder], (PACK.., Some(_)));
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

/// `seen` is where the drawing is on the body, if that could be measured.
pub fn of_paint(name: &str, parts: &[(Area, String)], seen: Option<&'static str>) -> Kind {
    const TYPES: &[(&str, Words)] = &[
        (
            "Body hair",
            "pubic, pube, bush, chest hair, body hair, armpit, happy trail",
        ),
        (
            "Makeup",
            "makeup, make up, eyeliner, eye liner, eyeshadow, eye shadow, lipstick, lips, blush, \
             mascara, eyelash, contour, highlight, cosmetic",
        ),
        (
            "War paint",
            "warpaint, war paint, facepaint, face paint, woad, pict",
        ),
        ("Nails", "nail, nailpolish, toenail, manicure"),
        (
            "Scars and marks",
            "scar, scarred, freckle, mole, birthmark, beauty mark, vitiligo, burn, stretch mark, \
             stretchmark, wrinkle, vein, pox, tan line, tanline",
        ),
        (
            "Dirt and blood",
            "dirt, dirty, mud, muddy, grime, soot, filth, blood, bloody, bruise, wound, gore",
        ),
    ];
    let texture = parts.first().map_or("", |(_, texture)| texture);
    let (folder, file) = texture.rsplit_once('\\').unwrap_or(("", texture));
    // The folder of a pack often says what all of it is.
    let said = [name, file, folder.rsplit('\\').next().unwrap_or("")].map(Said::by);
    let kind = Said::first(&said, TYPES);
    if kind.is_none() && [name, texture].into_iter().any(is_private) {
        return vec!["Private"];
    }
    let kind = kind.unwrap_or("Tattoos");
    let mut all = vec![kind];
    match kind {
        "Body hair" | "Nails" => (),
        "Makeup" => {
            const MAKEUP: &[(&str, Words)] = &[
                ("Eyeliner", "eyeliner, eye liner, mascara, eyelash"),
                ("Eyeshadow", "eyeshadow, eye shadow"),
                ("Lips", "lips, lipstick, lip"),
                ("Blush", "blush"),
                ("Contours", "contour, highlight"),
            ];
            all.extend(Said::first(&said, MAKEUP));
        }
        _ => {
            all.push(place_of(&said[..2], parts, seen));
            let style = (kind == "Tattoos").then(|| Said::first(&said[..2], STYLES));
            all.extend(style.flatten());
        }
    }
    all
}

const STYLES: &[(&str, Words)] = &[
    ("Dragons", "dragon, dovah, dovahkiin, alduin, wyrm"),
    (
        "Demons and skulls",
        "demon, devil, succubus, incubus, skull, skeleton, bone, death, reaper, daedra, \
             daedric, vampire, undead, curse",
    ),
    (
        "Flowers and plants",
        "flower, floral, rose, lotus, vine, lily, fleur, leaf, leaves, tree, blossom, \
             sakura, ivy, thorn, nature, petal, orchid, daisy",
    ),
    (
        "Animals",
        "animal, wolf, werewolf, raven, crow, bird, butterfly, bunny, rabbit, snake, \
             serpent, spider, fox, cat, bear, eagle, hawk, owl, deer, stag, lion, tiger, fish, \
             koi, manta, octopus, kraken, scorpion, horse, paw, moth, swallow, phoenix, feather",
    ),
    (
        "Nordic and tribal",
        "nord, nordic, norse, viking, celtic, tribal, knot, maori, polynesian, totem, shaman",
    ),
    (
        "Runes and magic",
        "rune, runic, magic, mage, arcane, warlock, wizard, witch, sigil, glyph, pentagram, \
             occult, spell, all seeing eye, allseeingeye, third eye, apocrypha",
    ),
    ("Hearts, stars and moons", "heart, star, moon, sun"),
    (
        "Faith and emblems",
        "dibella, mara, talos, hircine, paladin, divine, cross, angel, holy, emblem, crest, \
             thalmor, banner, sign, guild",
    ),
    (
        "Writing",
        "letter, text, kanji, script, writing, quote, word",
    ),
    (
        "Patterns",
        "pattern, line, stripe, dot, geometric, mandala, henna, lace, ornament, band",
    ),
];

/// On the body the name counts before what was measured, since it says what somebody meant.
fn place_of(said: &[Said], parts: &[(Area, String)], seen: Option<&'static str>) -> &'static str {
    const NECK: (&str, Words) = ("Neck", "neck, throat, collar");
    const ON_BODY: &[(&str, Words)] = &[
        NECK,
        (
            "Chest",
            "chest, breast, boob, sternum, cleavage, pec, front",
        ),
        (
            "Belly",
            "belly, stomach, womb, abdomen, navel, waist, tummy",
        ),
        ("Back", "back, spine, tramp"),
        (
            "Arms",
            "arm, forearm, shoulder, sleeve, bicep, wrist, elbow",
        ),
        ("Legs", "leg, thigh, calf, knee, ankle, butt, hip"),
    ];
    if parts.len() > 1 {
        return "Body";
    }
    match parts.first().map(|(area, _)| area) {
        Some(Area::Hands) => "Hands",
        Some(Area::Feet) => "Feet",
        // RaceMenu counts the neck to it, since both are one mesh.
        Some(Area::Face) => Said::first(said, &[NECK]).unwrap_or("Face"),
        Some(Area::Body) | None => {
            for said in said {
                let mut named = ON_BODY.iter().filter(|(_, words)| said.any(words));
                match (named.next(), named.next()) {
                    (Some(_), Some(_)) => return "Body",
                    (Some((place, _)), None) => return place,
                    _ => (),
                }
            }
            seen.unwrap_or("Body")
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
        of_paint(name, &[(area, path)], None).join("/")
    }

    #[test]
    fn tattoos_have_a_type_a_place_and_a_style() {
        use Area::{Body, Face, Hands};
        for (area, name, kind) in [
            (Body, "DragonBack", "Tattoos/Back/Dragons"),
            (Body, "[ST02] 08_Left arm Nokker", "Tattoos/Arms"),
            (Body, "butterflythigh2", "Tattoos/Legs/Animals"),
            (Body, "ChestHipLeg_Pattern", "Tattoos/Body/Patterns"),
            (
                Hands,
                "Rose for the back of the hand",
                "Tattoos/Hands/Flowers and plants",
            ),
            (Face, "Neck_Tribal", "Tattoos/Neck/Nordic and tribal"),
            (Face, "Warpaint 04", "War paint/Face"),
            (Face, "FMS EyeShadow Lid 01", "Makeup/Eyeshadow"),
            (Face, "Red Lipstick", "Makeup/Lips"),
            (Body, "Scars 3", "Scars and marks/Body"),
            (Hands, "Nails Black", "Nails"),
            (Body, "Trimmed Pubic 2", "Body hair"),
            // Neither about blood nor about a cat.
            (Body, "BloodborneArm", "Tattoos/Arms"),
            (Body, "Catalogue", "Tattoos/Body"),
        ] {
            assert_eq!(paint(area, name, "one.dds"), kind, "{name}");
        }
        // The name says nothing, so its file does, and then its folder.
        assert_eq!(
            paint(Face, "Number 4", "eyeliner\\bold.dds"),
            "Makeup/Eyeliner"
        );
        assert_eq!(
            paint(Body, "Number 4", "pack\\ravenback.dds"),
            "Tattoos/Back/Animals"
        );
        let seen = [(Body, "textures\\tattoo7.dds".to_owned())];
        assert_eq!(
            of_paint("Tattoo 7", &seen, Some("Back")),
            ["Tattoos", "Back"]
        );
        let set = [(Body, "a.dds".into()), (Hands, "b.dds".into())];
        assert_eq!(of_paint("Set", &set, None), ["Tattoos", "Body"]);
    }

    #[test]
    fn shapes_have_a_build() {
        let build = |size, waist, curves| {
            Some(Build {
                size,
                waist,
                curves,
            })
        };
        for (name, build, kind) in [
            ("OWBody - Petite", None, "Slim/Petite"),
            ("HIMBO Muscular", None, "Athletic/Muscular"),
            ("Natural Curvy Body", None, "Curvy"),
            ("Chubby", build(-20, 0, 0), "Heavy/Chubby"),
            ("Diamond", build(0, 1, 2), "Average"),
            ("Diamond", build(-12, -5, -6), "Slim/Petite"),
            ("Diamond", build(9, 2, 15), "Curvy"),
            ("Diamond", build(25, 5, 40), "Curvy/Very curvy"),
            ("Diamond", build(30, 25, 40), "Heavy/Chubby"),
            ("Diamond", None, "Other"),
        ] {
            assert_eq!(of_shape(name, build).join("/"), kind, "{name} {build:?}");
        }
    }

    #[test]
    fn what_nobody_should_have_is_known() {
        for (name, why) in [
            ("Zeroed Sliders", Some("is only for tests")),
            ("3BA Reference", Some("is only for tests")),
            ("Hagraven Body", Some("is for creatures")),
            ("Greatest", None),
            ("Curvy", None),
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
