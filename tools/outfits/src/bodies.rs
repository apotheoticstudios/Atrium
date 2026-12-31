//! Which body a slider set, a group or a preset is for. BodySlide has no field for it, so only
//! the names tell.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sex {
    Female,
    Male,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Body {
    pub name: &'static str,
    pub sex: Sex,
    words: &'static [&'static str],
    /// If this one is named, these say nothing: "CBBE 3BA" is for 3BA only.
    hides: &'static [&'static str],
    /// Bodies whose clothing fits as well, best first.
    pub also: &'static [&'static str],
}

const fn body(
    name: &'static str,
    sex: Sex,
    words: &'static [&'static str],
    hides: &'static [&'static str],
    also: &'static [&'static str],
) -> Body {
    Body {
        name,
        sex,
        words,
        hides,
        also,
    }
}

use Sex::{Female, Male};

/// That GT Softbody and COCO take clothing of 3BA, and TNG that of HIMBO, is a guess.
pub const BODIES: &[Body] = &[
    body(
        "GT Softbody",
        Female,
        &["softbody"],
        &["3BA", "CBBE", "BHUNP"],
        &["3BA", "CBBE"],
    ),
    body("3BA", Female, &["3ba", "3bbb"], &["CBBE"], &["CBBE"]),
    // Older clothing for CBBE is in the group "CBAdvanced".
    body("CBBE", Female, &["cbbe", "cbadvanced"], &[], &[]),
    body("BHUNP", Female, &["bhunp"], &["3BA", "UNP"], &["UNP"]),
    body("UNP", Female, &["unp", "uunp", "unpb"], &[], &[]),
    body("UBE", Female, &["ube"], &[], &[]),
    // No name tells it from the one for women. See `plan::own_folder`.
    body("UBE (men)", Male, &[], &[], &[]),
    // Its name is also that of a maker of clothing. See `plan::coco`.
    body("COCO (CBBE)", Female, &[], &[], &["3BA", "CBBE"]),
    body("COCO (UNP)", Female, &[], &[], &["BHUNP", "UNP"]),
    body("TBD", Female, &["tbd", "dibella"], &[], &[]),
    body("TNG", Male, &["tng"], &[], &["HIMBO"]),
    body("HIMBO", Male, &["himbo"], &[], &[]),
    body("SOS", Male, &["sos"], &[], &[]),
    body("SAM", Male, &["sam"], &[], &[]),
];

pub fn by_name(name: &str) -> Option<&'static Body> {
    BODIES.iter().find(|b| b.name.eq_ignore_ascii_case(name))
}

/// The bodies that a text names. Empty if it names none.
pub fn named_in(text: &str) -> Vec<&'static Body> {
    // "3BA to UBE" makes clothing for UBE.
    let target = text.rsplit_once(" to ").map(|(_, target)| find(target));
    target
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| find(text))
}

fn find(text: &str) -> Vec<&'static Body> {
    // With SMP it is only the name of the physics: "CBBE Body SMP (3BBB)" comes with CBBE itself.
    let lower = text
        .to_lowercase()
        .replace("smp (3bbb", "smp")
        .replace("smp 3bbb", "smp");
    let words = words(text);
    // Short words must stand alone, or "ube" would be found in "tube".
    let has = |word: &&str| {
        let long = word.len() > 3 || word.starts_with(|c: char| c.is_ascii_digit());
        if long {
            lower.contains(word)
        } else {
            words.iter().any(|w| w == word)
        }
    };
    let all: Vec<_> = BODIES.iter().filter(|b| b.words.iter().any(has)).collect();
    let hidden = |b: &Body| all.iter().any(|other| other.hides.contains(&b.name));
    all.iter().copied().filter(|b| !hidden(b)).collect()
}

/// The words of a text in lower case. "BellyTBD" gives "bellytbd", "belly" and "tbd", and "RSKid"
/// gives "rskid", "rs" and "kid".
pub fn words(text: &str) -> Vec<String> {
    let mut all = Vec::new();
    for word in text.split(|c: char| !c.is_alphanumeric()) {
        all.push(word.to_lowercase());
        let mut part = String::new();
        let mut before = ' ';
        let mut rest = word.chars().peekable();
        while let Some(c) = rest.next() {
            let last_capital = rest.peek().is_some_and(|next| next.is_lowercase());
            if c.is_uppercase() && (before.is_lowercase() || last_capital) {
                all.push(std::mem::take(&mut part));
            }
            part.extend(c.to_lowercase());
            before = c;
        }
        all.push(part);
    }
    all
}

/// Clothing and bodies of children are never built. This has no setting, on purpose. It is wide:
/// a piece for adults that is left out by mistake does no harm.
pub fn is_for_children(text: &str) -> bool {
    const ANYWHERE: &[&str] = &[
        "child",
        "kids",
        "toddler",
        "preteen",
        "teenage",
        "underage",
        "schoolgirl",
        "schoolboy",
        "adoptable",
        "enfant",
        "shota",
        "monli",
    ];
    const ALONE: &[&str] = &[
        "kid", "kiddo", "teen", "teens", "baby", "infant", "girls", "boys", "loli", "lolis",
    ];
    let lower = text.to_lowercase();
    // As in "Kid01".
    let plain = text.replace(|c: char| c.is_numeric(), " ");
    ANYWHERE.iter().any(|word| lower.contains(word))
        || words(&plain)
            .iter()
            .any(|word| ALONE.contains(&word.as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(text: &str) -> Vec<&str> {
        named_in(text).iter().map(|b| b.name).collect()
    }

    #[test]
    fn finds_the_body_in_real_names() {
        for (text, expected) in [
            ("CBBE Body", vec!["CBBE"]),
            ("CBBE 3BBB Body Amazing", vec!["3BA"]),
            ("CBBE Body SMP (3BBB)", vec!["CBBE"]),
            ("Vtaw Wardrobe 5 (CBBE SMP 3BBB)", vec!["CBBE"]),
            ("[CBBE 3BA] Champion Dress SMP", vec!["3BA"]),
            ("Vtaw Wardrobe 5 (CBBE 3BA)", vec!["3BA"]),
            ("BHUNP 3BBB Advanced Ver 4", vec!["BHUNP"]),
            ("HIMBO Ref - Vanilla Nude High Poly", vec!["HIMBO"]),
            ("Leather HIMBO (TNG)", vec!["TNG", "HIMBO"]),
            ("11 3BA to UBE 2.0", vec!["UBE"]),
            ("Bodyslide GTSoftbody CBBE", vec!["GT Softbody"]),
            ("Road to Whiterun CBBE", vec!["CBBE"]),
            ("CBBE Road to Whiterun", vec!["CBBE"]),
            ("DevourmentSE - MacrossBellyTBD-VoreOnly", vec!["TBD"]),
            ("SoS Body", vec!["SOS"]),
            ("CBAdvanced", vec!["CBBE"]),
            ("cbbedress", vec!["CBBE"]),
            ("UNP Dress", vec!["UNP"]),
            ("UUNP Special", vec!["UNP"]),
            ("UNPB Boots", vec!["UNP"]),
            ("The Dibella Body", vec!["TBD"]),
            ("SAM Light", vec!["SAM"]),
            ("Test Tube Same Listing", vec![]),
        ] {
            assert_eq!(names(text), expected, "{text}");
        }
    }

    #[test]
    fn every_body_that_is_referred_to_exists() {
        for b in BODIES {
            for name in b.hides.iter().chain(b.also) {
                assert_eq!(
                    by_name(name).map(|o| o.sex),
                    Some(b.sex),
                    "{} of {}",
                    name,
                    b.name
                );
            }
        }
    }

    #[test]
    fn knows_clothing_of_children() {
        // Each word by itself, or one that gets lost would not be noticed.
        let words = "child kids toddler preteen teenage underage schoolgirl schoolboy adoptable \
                     enfant shota monli kid kiddo teen teens baby infant girls boys loli lolis";
        for word in words.split_whitespace() {
            assert!(is_for_children(&format!("Dress 3BA ({word})")), "{word}");
        }
        for text in [
            "ChildrenClothes01",
            "Fancy dress (Kids)",
            "teen_dress CBBE",
            "childbody",
            "RSKid01Dress",
            "Tunic_kid2",
            "Boys Clothes",
            "Baby Blanket",
        ] {
            assert!(is_for_children(text), "{text}");
        }
        for text in ["Kidney belt", "Steel Plate CBBE", "Canteen", "Cowgirl"] {
            assert!(!is_for_children(text), "{text}");
        }
    }
}
