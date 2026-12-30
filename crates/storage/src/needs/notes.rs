//! What the page of a mod says about the mods that it lists as needed. Nexus Mods has only a name
//! and a note for each of them, so this knows how authors write what not everybody needs and where
//! only one of several is needed. What stays unclear is for the person to check: a missing mod is
//! worse than a question.
use super::BEES;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// What a mod is made for, where there are others for the same: a body, or an edition of Skyrim.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Fits {
    Cbbe,
    #[serde(rename = "3ba")]
    Ba3,
    Coco,
    Tbd,
    Bhunp,
    Unp,
    Ube,
    Himbo,
    Vanilla,
    Se,
    Ae,
}
use Fits::*;

/// The pages of the bodies on Nexus Mods, each with files that hardly any other mod has. Outfits
/// bring the lists of BodySlide along, so most of those say nothing.
pub(super) const BODIES: [(u32, Fits, &[&str]); 9] = [
    (198, Cbbe, &["cbbe.esp", "cbbe.esl"]),
    (
        29023,
        Cbbe,
        &["calientetools/bodyslide/slidersets/cbbe body smp.osp"],
    ),
    (30174, Ba3, &["3bbb.esp"]),
    (62052, Coco, &["coco3bbb.esp", "racemenumorphscoco.esp"]),
    (
        35575,
        Tbd,
        &["calientetools/bodyslide/slidersets/tbd smp.osp"],
    ),
    (31126, Bhunp, &["bhunp3bbb.esp"]),
    (1699, Unp, &["unpr.esp"]),
    (92989, Ube, &["ube_allrace.esp"]),
    (46311, Himbo, &["himbo.esp"]),
];
/// Physics for CBBE, and a body for races of its own. Both go with another body.
const WITH_OTHERS: [u32; 2] = [29023, 92989];

/// The body that all of these are about, if it is one. Some are made on top of another one.
pub(super) fn body_of(found: impl IntoIterator<Item = Fits>) -> Option<Fits> {
    let mut found: BTreeSet<_> = found.into_iter().collect();
    for (own, below) in [
        (Bhunp, &[Unp, Ba3][..]),
        (Coco, &[Ba3, Cbbe]),
        (Tbd, &[Ba3, Cbbe]),
        (Ba3, &[Cbbe]),
    ] {
        if found.contains(&own) {
            found.retain(|one| !below.contains(one));
        }
    }
    (found.len() == 1).then(|| found.pop_first()).flatten()
}

/// What is known about one mod on the list.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sign {
    pub optional: bool,
    /// Nothing says clearly whether everybody needs it.
    pub check: bool,
    /// Only one of those with the same number is needed.
    pub choice: Option<u32>,
    /// Which of them is right for whom.
    pub fits: Option<Fits>,
}

/// Sorts all that a page lists: the page of each one if it is on Nexus Mods, its name and its note.
pub fn sort(listed: &[(Option<u32>, &str, &str)]) -> Vec<Sign> {
    let says: Vec<_> = listed
        .iter()
        .map(|(page, name, note)| match says(name, note) {
            // Whoever has a newer Skyrim has that already, which Atrium knows better.
            Says::Old if *page == Some(BEES) => Says::Needed,
            says => says,
        })
        .collect();
    let names: Vec<_> = listed.iter().map(|(_, name, _)| words(name)).collect();
    let body = |i: usize| {
        let (page, ..) = listed[i];
        let known = BODIES.iter().find(|(id, ..)| page == Some(*id));
        known
            .filter(|(id, ..)| !WITH_OTHERS.contains(id))
            .map(|(_, body, _)| *body)
    };

    // Those with the same number belong together.
    let mut group: Vec<_> = (0..listed.len()).collect();
    let mut join = |all: &[usize]| {
        // Atrium only gets what is on Nexus Mods, so the rest is no choice for it.
        let all: Vec<_> = all.iter().filter(|i| listed[**i].0.is_some()).collect();
        for pair in all.windows(2) {
            let (a, b) = (group[*pair[0]], group[*pair[1]]);
            let (to, from) = (a.min(b), a.max(b));
            group
                .iter_mut()
                .filter(|own| **own == from)
                .for_each(|own| *own = to);
        }
    };
    let open: Vec<_> = (0..listed.len())
        .filter(|i| !matches!(says[*i], Says::Optional | Says::Only))
        .collect();
    for &i in &open {
        let others = others(listed[i].2, &names[i]);
        let named = |j: &&usize| **j != i && others.iter().any(|one| is_called(&names[**j], one));
        let wanted = |j: &usize| says[*j] != Says::Optional;
        for j in (0..listed.len()).filter(wanted).filter(|j| named(&j)) {
            join(&[i, j]);
        }
        let same = |j: &&usize| listed[i].2.trim() == listed[**j].2.trim();
        if says[i] == Says::OneOfThese {
            open.iter().filter(same).for_each(|j| join(&[i, *j]));
        }
    }
    for women in [true, false] {
        let own = open.iter().copied();
        let own: Vec<_> = own
            .filter(|i| body(*i).is_some_and(|body| (body != Himbo) == women))
            .collect();
        let kinds: BTreeSet<_> = own.iter().filter_map(|i| body(*i)).collect();
        // One that is made on top of the other needs both, unless the notes tell them apart.
        let apart = |i: &usize| {
            says[*i] != Says::Needed
                || body_in(&words(listed[*i].2)).is_some_and(|own| body(*i) == Some(own))
        };
        if kinds.len() > 1 && (body_of(kinds).is_none() || own.iter().all(apart)) {
            join(&own);
        }
    }
    for i in 0..listed.len() {
        for j in i + 1..listed.len() {
            let none = says[i] == Says::Optional || says[j] == Says::Optional;
            if !none && same_for_others(&names[i], &names[j]) {
                join(&[i, j]);
            }
        }
    }

    let sign = |i: usize| {
        let all: Vec<_> = (0..listed.len())
            .filter(|j| group[*j] == group[i])
            .collect();
        if all.len() > 1 {
            let (_, _, note) = listed[i];
            // "SE" is in many names, and only says something where it tells them apart.
            let editions = all.iter().all(|j| edition(&names[*j]).is_some());
            return Sign {
                choice: Some(group[i] as u32),
                fits: body(i)
                    .or_else(|| body_in(&names[i]))
                    .or_else(|| body_in(&words(note)))
                    .or_else(|| edition(&names[i]).filter(|_| editions)),
                ..Sign::default()
            };
        }
        Sign {
            optional: matches!(says[i], Says::Optional | Says::Only | Says::Depends),
            check: matches!(
                says[i],
                Says::Unclear | Says::Old | Says::Or | Says::OneOfThese
            ),
            ..Sign::default()
        }
    };
    (0..listed.len()).map(sign).collect()
}

/// What a note says by itself.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Says {
    Needed,
    Unclear,
    /// It or another one, which may be on the list.
    Or,
    /// Several on the list have such a note, and one of them is needed.
    OneOfThese,
    /// Only with some other version of Skyrim.
    Old,
    /// Only with some other mod or some choice.
    Depends,
    /// The same, and most do not have that.
    Only,
    Optional,
}

/// Text in small letters without its punctuation.
fn words(text: &str) -> Vec<String> {
    let text = text.to_lowercase().replace('’', "'");
    text.split(|c: char| !c.is_alphanumeric() && c != '\'')
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect()
}
/// Whether words that stand between spaces have some of these next to each other.
fn has(words: &str, some: &[&str]) -> bool {
    some.iter().any(|some| words.contains(&format!(" {some} ")))
}

fn says(name: &str, note: &str) -> Says {
    let name = words(name);
    let is = |some: &[&str]| name.iter().any(|word| some.contains(&&word[..]));
    if is(&["vr"]) && !is(&["se", "sse", "ae", "ng", "supports"]) {
        return Says::Optional;
    }
    let note = note.trim().to_lowercase();
    if note.is_empty() {
        return Says::Needed;
    }
    let mut parts = vec![String::new()];
    let mut before = ' ';
    for c in note.chars() {
        // A point in a number ends nothing.
        if matches!(c, '\n' | ';' | '。') || c == ' ' && matches!(before, '.' | '!' | '?') {
            parts.push(String::new());
        } else {
            parts.last_mut().unwrap().push(c);
        }
        before = c;
    }
    let parts: Vec<_> = parts
        .iter()
        .map(|part| format!(" {} ", words(part).join(" ")))
        .collect();
    // What follows is often about something else, as in "Required. Not needed for the patch".
    let first = &parts[0][..];
    let starts = |some: &[&str]| {
        some.iter()
            .any(|some| first[1..].starts_with(&format!("{some} ")))
    };
    let anywhere = |some: &[&str]| parts.iter().any(|part| has(part, some));

    if has(first, &["not optional", "non optional", "isn't optional"]) {
        return Says::Needed;
    }
    let without = |part: &String| {
        let part = part.trim_end();
        part.ends_with(" works without") || part.ends_with(" work without")
    };
    if has(first, &NOT_NEEDED) || anywhere(&WITHOUT) || parts.iter().any(without) || starts(&SOFT) {
        return Says::Optional;
    }
    let required = starts(&REQUIRED);
    if starts(&["optional"]) {
        return Says::Optional;
    }
    // "Choose one for your version" is about the files of this one.
    let files = ["version", "versions", "file", "files", "edition", "option"];
    if anywhere(&ONE_OF_THESE) && !anywhere(&files) || note.contains("どちらか") {
        return Says::OneOfThese;
    }
    if starts(&["alternative", "a newer alternative", "an alternative"]) {
        return Says::Depends;
    }
    // Whoever plays in VR needs the other one.
    if starts(&["or vr", "or the vr"]) {
        return Says::Needed;
    }
    if starts(&["or", "this or", "alternatively"]) {
        return Says::Or;
    }
    if has(first, &["only", "if", "when", "for anyone", "lower than"])
        && has(first, &["1 5", "1 6"])
        || has(
            first,
            &[
                "or earlier",
                "or older",
                "older version",
                "older versions",
                "lower than",
            ],
        )
    {
        return Says::Old;
    }
    if has(first, &ONLY) {
        return Says::Only;
    }
    if has(first, &SOMETIMES) || starts(&["if"]) {
        return Says::Depends;
    }
    if has(first, &["vr"]) && !has(first, &["se", "sse", "ae", "special"]) {
        return Says::Optional;
    }
    let patch = first.find(" patch ").or_else(|| first.find(" patches "));
    if !required && patch.is_some() && first.ends_with(" required ") {
        return Says::Unclear;
    }
    // "Mandatory to get all patches" is not about one of them.
    if patch.is_some_and(|at| !required || first[..=at].contains(" for ")) {
        return Says::Optional;
    }
    if required {
        return Says::Needed;
    }
    if has(first, &OPTIONAL) && !has(first, &["optional file", "optional files"]) {
        return Says::Optional;
    }
    if OPTIONAL_ELSEWHERE.iter().any(|word| note.contains(word)) {
        return Says::Optional;
    }
    if NEEDED_ELSEWHERE.iter().any(|word| note.contains(word)) {
        return Says::Needed;
    }
    // Nobody here can read the rest.
    let foreign = note.chars().filter(|c| c.is_alphabetic() && *c > '\u{24f}');
    if has(first, &UNCLEAR) || foreign.count() > 1 {
        return Says::Unclear;
    }
    Says::Needed
}
/// Counts in every sentence.
const WITHOUT: [&str; 17] = [
    "works without it",
    "work without it",
    "works fine without it",
    "work fine without it",
    "works without them",
    "can be skipped",
    "not mandatory",
    "not really a requirement",
    "not really required",
    "not actually required",
    "not necessarily required",
    "not needed if",
    "not required if",
    "not necessary if",
    "not this mod",
    "added by other mods",
    "not a requirement",
];
const NOT_NEEDED: [&str; 15] = [
    "not required",
    "not needed",
    "not necessary",
    "isn't required",
    "isn't needed",
    "not technically required",
    "not strictly required",
    "technically not required",
    "not a hard requirement",
    "no longer needed",
    "no longer required",
    "no files needed",
    "soft requirement",
    "soft req",
    "soft dependency",
];
const SOFT: [&str; 1] = ["soft"];
const ONE_OF_THESE: [&str; 9] = [
    "only one",
    "just one",
    "either one",
    "either of",
    "choose one",
    "pick one",
    "one of these",
    "one of those",
    "one or the other",
];
const ONLY: [&str; 8] = [
    "only if",
    "only for",
    "only when",
    "only needed",
    "only required",
    "only necessary",
    "for optional",
    "for the optional",
];
const SOMETIMES: [&str; 9] = [
    "if you",
    "if you're",
    "if you've",
    "if your",
    "if using",
    "if the",
    "when using",
    "when you",
    "when you're",
];
const REQUIRED: [&str; 11] = [
    "required",
    "requires",
    "require",
    "mandatory",
    "hard",
    "must",
    "need",
    "needed",
    "necessary",
    "always",
    "100",
];
const OPTIONAL: [&str; 7] = [
    "optional",
    "optionally",
    "recommended",
    "recommend",
    "suggested",
    "credit",
    "credits",
];
const UNCLEAR: [&str; 9] = [
    "maybe",
    "perhaps",
    "might",
    "kind of",
    "sort of",
    "could",
    "can be used",
    "option",
    "useful",
];
/// Parts of words in other languages, as their pages have them.
const OPTIONAL_ELSEWHERE: [&str; 15] = [
    "optionnel",
    "facultati",
    "opcional",
    "opzional",
    "opcjonal",
    "nicht erforderlich",
    "nicht notwendig",
    "empfohlen",
    "опцион",
    "опційн",
    "необязательн",
    "任意",
    "可选",
    "可選",
    "不要",
];
const NEEDED_ELSEWHERE: [&str; 12] = [
    "obligat",
    "erforderlich",
    "benötigt",
    "requis",
    "necesari",
    "wymagan",
    "обязательн",
    "обов'язков",
    "必须",
    "必須",
    "必要",
    "前置",
];

/// What a note names after "or" as another way, as in "This or Pandora, you need only one".
fn others(note: &str, own: &[String]) -> Vec<Vec<String>> {
    let note = note.to_lowercase().replace(':', " ").replace(" - ", ", ");
    let mut found = Vec::new();
    for part in note.split([',', ';', '.', '!', '?', '(', ')', '/', '\n', '"']) {
        let words = words(part);
        for (at, word) in words.iter().enumerate() {
            let before = &words[..at];
            let is_way = match &word[..] {
                "or" => {
                    let first = before.split(|word| word == "or").next().unwrap_or_default();
                    first.is_empty()
                        || first.ends_with(&["this".to_owned()])
                        || is_called(own, first)
                }
                "to" => before.last().is_some_and(|word| word == "alternative"),
                "of" => before.last().is_some_and(|word| word == "instead"),
                _ => false,
            };
            if !is_way {
                continue;
            }
            let name = words[at + 1..]
                .iter()
                .skip_while(|word| matches!(&word[..], "alternatively" | "the" | "use"));
            let name: Vec<_> = name.take_while(|word| !ENDS.contains(&&word[..])).collect();
            found.push(name.into_iter().cloned().collect());
        }
    }
    found
}
/// Words after which a note goes on about something else.
const ENDS: [&str; 17] = [
    "or", "but", "as", "for", "if", "you", "your", "which", "that", "because", "is", "and", "with",
    "will", "any", "other", "maybe",
];
/// Whether a mod goes by some words: they are in its name, or are its first letters like OAR.
fn is_called(name: &[String], other: &[String]) -> bool {
    match other {
        [] => false,
        [one] => {
            let letters = name.iter().take(one.chars().count());
            let letters: String = letters.filter_map(|word| word.chars().next()).collect();
            one.chars().count() > 2 && (name.contains(one) || letters == *one)
        }
        _ => name.windows(other.len()).any(|part| part == other),
    }
}

fn body_in(words: &[String]) -> Option<Fits> {
    let body = |word: &String| BODY_WORDS.iter().find(|(own, _)| own == word);
    body_of(words.iter().filter_map(body).map(|(_, body)| *body))
}
const BODY_WORDS: [(&str, Fits); 12] = [
    ("cbbe", Cbbe),
    ("3ba", Ba3),
    ("3bbb", Ba3),
    ("coco", Coco),
    ("tbd", Tbd),
    ("bhunp", Bhunp),
    ("uunp", Unp),
    ("unp", Unp),
    ("unpb", Unp),
    ("ube", Ube),
    ("himbo", Himbo),
    ("vanilla", Vanilla),
];
/// The numbers of versions are apart here, as in `1 5 97`.
fn edition(words: &[String]) -> Option<Fits> {
    let text = format!(" {} ", words.join(" "));
    match (
        has(&text, &["se", "sse", "1 5 97", "1 5"]),
        has(&text, &["ae", "1 6", "1 6 1170", "1 6 640"]),
    ) {
        (true, false) => Some(Se),
        (false, true) => Some(Ae),
        _ => None,
    }
}
const SIZES: [&str; 5] = ["512", "1k", "2k", "4k", "8k"];

/// Whether two names are the same but for a body, an edition of Skyrim or the size of textures.
fn same_for_others(one: &[String], other: &[String]) -> bool {
    // A body for men does not take the place of one for women.
    let apart = |a, b| a != b && ((a == Himbo) == (b == Himbo) || [a, b].contains(&Vanilla));
    let differ = |of: fn(&[String]) -> Option<Fits>| matches!((of(one), of(other)), (Some(a), Some(b)) if apart(a, b));
    let sizes = |name: &[String]| {
        let own = name.iter().filter(|word| SIZES.contains(&&word[..]));
        own.cloned().collect::<Vec<_>>()
    };
    let (a, b) = (sizes(one), sizes(other));
    let sized = !a.is_empty() && !b.is_empty() && a != b;
    let rest = |name: &[String]| {
        let own = name.iter().filter(|word| {
            let word = &word[..];
            !BODY_WORDS.iter().any(|(own, _)| *own == word)
                && !SIZES.contains(&word)
                && !["se", "sse", "ae", "for", "version", "edition", "body"].contains(&word)
                && word.parse::<u32>().is_err()
        });
        own.cloned().collect::<Vec<_>>()
    };
    let own = rest(one);
    (differ(body_in) || differ(edition) || sized) && !own.is_empty() && own == rest(other)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each one as `needed`, `optional`, `check` or its choice with what it fits.
    fn sorted(listed: &[(u32, &str, &str)]) -> Vec<String> {
        let listed: Vec<_> = listed
            .iter()
            .map(|(page, name, note)| (Some(*page), *name, *note))
            .collect();
        let word = |sign: Sign| match sign {
            Sign {
                choice: Some(choice),
                fits,
                optional: false,
                check: false,
            } => match fits.map(|fits| serde_json::to_value(fits).unwrap()) {
                Some(fits) => format!("{choice} {}", fits.as_str().unwrap()),
                None => choice.to_string(),
            },
            sign if sign.optional && !sign.check => "optional".into(),
            sign if sign.check && !sign.optional => "check".into(),
            sign => {
                assert_eq!(sign, Sign::default());
                "needed".into()
            }
        };
        sort(&listed).into_iter().map(word).collect()
    }

    #[test]
    fn a_note_tells_who_needs_it() {
        // Most of these are from pages on Nexus Mods.
        let optional = [
            "Optional",
            "(optional)",
            "OPTIONAL - only needed for the menu",
            "Recommended, but optional.",
            "For the patch",
            "(for the patch)",
            "for its patch only",
            "Patch for this lovely mod",
            "Thieves Guild Requirements patches (Official Patch Hub)",
            "Install for Optional Voices",
            "Required if using the optional DBVO pack for this mod under the optional files section",
            "required only if using this mod",
            "Required, when using XPMS(S)E MCM",
            "Needed if the patch is choosen during installation",
            "Not Required, but highly reccomended!",
            "Isn’t needed any more",
            "soft req for matching visuals",
            "Necessary if you want the MCM (v3.5)",
            "Needed if you're using the wigs",
            "Alternative to FNIS",
            "A newer alternative to Oak. Not needed if you plan to use Ash.",
            "or Nemesis or Pandora. This is required for animations added by other mods.",
            "or FNIS or Pandora. Not this mod.",
            "For Skyrim VR 1.4.15",
            "Must have for the High Heels to be above the ground. But the mod works without it as well.",
            "For the size features (or Oak). Everything else works without",
            "For the settings page. The camera works without it.",
            "For the sliders to work; can be skipped if you don't plan to use them.",
            "Needed for silent dialogue - not mandatory.",
            "This is not really a requirement, but it looks better",
            "Choose this OR Dear Diary. Optional, not required if you have a big screen",
            "Facultatif",
            "Opcional, para el menú",
            "Опционально",
            "Опційно - для роботи меню MCM.",
            "任意：エマの衣装。プロンプトには不要です。",
            "可选",
        ];
        let needed = [
            "",
            "Required",
            "Hard requirement.",
            "Not optional!",
            "This isn't optional",
            "non-optional",
            "Required, and get the optional patch",
            "Main file and optional files",
            "Mandatory to get all official patches",
            "Required for the MCM to work",
            "Required. Not needed for the patch",
            "For Skyrim Special Edition (choose the file for your game version)",
            "SE 2.0.17 or VR 2.0.10 or AE 2.1.3",
            "Either for AE or SE depending on your game version",
            "Required matching your Skyrim SE/AE game version (1.5.97, 1.6.1170, or 1.7.104+)",
            "Solves an error in SKSE plugins",
            "1.50.1 or later. XP32 skeleton is NOT required.",
            "Or VR Address Library",
            "Choose any options during installation.",
            "Choose one of the files for your version",
            "Obligatoire",
            "Obligatorio",
            "Wird benötigt",
            "必须",
            "原模组前置",
            "1.2.5 sürümünün çevirisidir",
        ];
        let check = [
            "Or maybe one of its alternatives",
            "This or DMK, as the latest one needs it",
            "Install only one body replacer",
            "Kind of required for every load order",
            "For those with trouble, this could fix it.",
            "The option file uses the teeth texture of this MOD.",
            "\"Oak Patch\" required",
            "Only if you play in 1.5 of course",
            "Only for older versions of Skyrim SE (Example 1.5.97)",
            "Required for anyone running Skyrim v1.6.640 or earlier",
            "Основа",
            "主要的",
        ];
        for (all, word) in [
            (&optional[..], "optional"),
            (&needed, "needed"),
            (&check, "check"),
        ] {
            for note in all {
                assert_eq!(sorted(&[(1, "Oak", note)]), [word], "{note}");
            }
        }
        for (name, word) in [
            ("VR Address Library for SKSEVR", "optional"),
            ("Skyrim Script Extender for VR (SKSEVR)", "optional"),
            ("Spell Wheel VR", "optional"),
            ("CBPC - Physics with Collisions for SSE and VR", "needed"),
            (
                "Campfire - Complete Camping System (Supports Skyrim VR)",
                "needed",
            ),
            ("Crash Logger SSE AE VR - PDB support", "needed"),
            ("VRIK Player Avatar", "needed"),
        ] {
            assert_eq!(sorted(&[(1, name, "")]), [word], "{name}");
        }
        // Atrium knows whether this Skyrim has that one.
        let old = "If you are using a version of the game lower than 1.6.1130";
        assert_eq!(sorted(&[(BEES, "Backported", old)]), ["needed"]);
    }

    #[test]
    fn one_of_several_is_a_choice() {
        const CBBE: &str = "Caliente's Beautiful Bodies Enhancer -CBBE-";
        const BA3: &str = "CBBE 3BA (3BBB)";
        const BHUNP: &str = "BHUNP (UUNP Next Generation) SSE";
        const COCO: &str = "COCO BODY SE (CBBE 3BBB and UUNP 3BBB)";
        type Case<'a> = (&'a [(u32, &'a str, &'a str)], &'a [&'a str]);
        let cases: &[Case] = &[
            // The same mod for several bodies.
            (
                &[
                    (1, "Cool Female Skin CBBE", ""),
                    (2, "Oak", ""),
                    (3, "Cool Female Skin BHUNP", ""),
                ],
                &["0 cbbe", "needed", "0 bhunp"],
            ),
            (
                &[
                    (1, "Cool Skin - CBBE 3BA", "Only if you use 3BA"),
                    (2, "Cool Skin (UNP)", "Only if you use UNP"),
                    (3, "Cool Skin for Vanilla", "if you use neither"),
                ],
                &["0 3ba", "0 unp", "0 vanilla"],
            ),
            (
                &[(1, "Oak Armor HIMBO", ""), (2, "Oak Armor - Vanilla", "")],
                &["0 himbo", "0 vanilla"],
            ),
            // For several editions of Skyrim, and textures of several sizes.
            (
                &[(1, "Oak for SE 1.5.97", ""), (2, "Oak for AE 1.6.1170", "")],
                &["0 se", "0 ae"],
            ),
            (
                &[(1, "Oak Trees 2K", ""), (2, "Oak Trees 4K", "")],
                &["0", "0"],
            ),
            // The bodies themselves.
            (
                &[
                    (31126, BHUNP, "Install only one body replacer"),
                    (30174, BA3, "Install only one body replacer"),
                    (62052, COCO, "Install only one body replacer"),
                ],
                &["0 bhunp", "0 3ba", "0 coco"],
            ),
            (
                &[
                    (198, CBBE, ""),
                    (
                        1699,
                        "UNP Female Body Renewal",
                        "Or any other UNP based replacer",
                    ),
                ],
                &["0 cbbe", "0 unp"],
            ),
            (
                &[
                    (198, CBBE, "Strict Requirement for CBBE main file"),
                    (30174, BA3, "Strict Requirement for 3BA main file"),
                ],
                &["0 cbbe", "0 3ba"],
            ),
            (
                &[
                    (31126, BHUNP, "If you're using BHUNP"),
                    (30174, BA3, "If you're using CBBE 3BBB"),
                ],
                &["0 bhunp", "0 3ba"],
            ),
            // Tools that a note names, by a word of their name or by its first letters.
            (
                &[
                    (1, "Pandora Behaviour Engine Plus", "This or Nemesis"),
                    (2, "Oak", ""),
                    (
                        3,
                        "Project New Reign - Nemesis Unlimited Behavior Engine",
                        "This or Pandora, you need only one of them. The easy way: install it.",
                    ),
                ],
                &["0", "needed", "0"],
            ),
            (
                &[
                    (1, "Dynamic Animation Replacer", ""),
                    (2, "Open Animation Replacer", "or alternatively: DAR"),
                ],
                &["0", "0"],
            ),
            (
                &[
                    (1, "Open Animation Replacer", "oar or dar"),
                    (2, "Dynamic Animation Replacer", "Required"),
                ],
                &["0", "0"],
            ),
            (
                &[
                    (1, "Fores New Idles in Skyrim SE - FNIS SE", ""),
                    (2, "Nemesis", "Alternative to FNIS"),
                ],
                &["0", "0"],
            ),
            (
                &[
                    (
                        1,
                        "Dirt and Blood",
                        "This or Keep It Clean. Either one is enough.",
                    ),
                    (
                        2,
                        "Keep It Clean",
                        "This or Dirt and Blood. Either one is enough.",
                    ),
                ],
                &["0", "0"],
            ),
            (
                &[
                    (
                        1,
                        "Animation Injector",
                        "This or Pandora, you need only one of them.",
                    ),
                    (
                        2,
                        "Pandora Behaviour Engine Plus",
                        "Only if you do not use Animation Injector.",
                    ),
                ],
                &["0", "0"],
            ),
            // These only look like a choice.
            (
                &[(1, "Oak Armor - CBBE", ""), (2, "Oak Armor - HIMBO", "")],
                &["needed", "needed"],
            ),
            (
                &[
                    (198, CBBE, "Base body for the 3BA setup."),
                    (30174, BA3, "Use the matching 3BA body and physics setup."),
                ],
                &["needed", "needed"],
            ),
            (&[(198, CBBE, ""), (30174, BA3, "")], &["needed", "needed"]),
            (
                &[(30174, BA3, ""), (46311, "Male Body -HIMBO-", "")],
                &["needed", "needed"],
            ),
            (
                &[
                    (
                        198,
                        CBBE,
                        "Only for the 3BA versions. Base body and textures.",
                    ),
                    (30174, BA3, "Only for the 3BA versions. Body and physics."),
                    (
                        92989,
                        "UBE 2.0",
                        "Only for the UBE versions. Body and races.",
                    ),
                ],
                &["optional", "optional", "optional"],
            ),
            (
                &[
                    (1, "Immersive Armors", ""),
                    (2, "Immersive Armors - SSE CBBE 3BA BodySlide", ""),
                ],
                &["needed", "needed"],
            ),
            (
                &[
                    (1, "JK's Bannered Mare", ""),
                    (2, "JK's Sleeping Giant Inn", ""),
                ],
                &["needed", "needed"],
            ),
            (
                &[(1, "moreHUD SE", ""), (2, "moreHUD Inventory Edition", "")],
                &["needed", "needed"],
            ),
            (
                &[
                    (1, "SKSE", "Pick one of the files for your version"),
                    (
                        2,
                        "Address Library",
                        "Pick one of the files for your version",
                    ),
                ],
                &["needed", "needed"],
            ),
            (
                &[
                    (
                        1,
                        "Address Library for SKSE Plugins",
                        "Or VR Address Library",
                    ),
                    (
                        2,
                        "VR Address Library for SKSEVR",
                        "or Address Library for SKSE",
                    ),
                ],
                &["needed", "optional"],
            ),
            // Nobody has to install either of them.
            (
                &[
                    (
                        1,
                        "Dear Diary",
                        "Optional, looks better. Choose this OR Wider MCM Menu.",
                    ),
                    (2, "Wider MCM Menu", "Optional. Choose this OR Dear Diary."),
                ],
                &["optional", "optional"],
            ),
        ];
        for (listed, wanted) in cases {
            assert_eq!(&sorted(listed), wanted, "{listed:?}");
        }
    }

    #[test]
    fn what_is_on_another_site_is_no_choice() {
        let listed = [(Some(1), "Skin CBBE", ""), (None, "Skin BHUNP", "")];
        assert_eq!(sort(&listed), [Sign::default(); 2]);
    }

    #[test]
    fn a_body_on_top_of_another_counts() {
        for (found, body) in [
            (&[Cbbe][..], Some(Cbbe)),
            (&[Ba3, Cbbe], Some(Ba3)),
            (&[Coco, Ba3, Cbbe], Some(Coco)),
            (&[Bhunp, Unp], Some(Bhunp)),
            (&[Cbbe, Bhunp], None),
            (&[Coco, Tbd], None),
            (&[], None),
        ] {
            assert_eq!(body_of(found.iter().copied()), body, "{found:?}");
        }
    }
}
