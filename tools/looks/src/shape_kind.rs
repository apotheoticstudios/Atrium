//! Which kind of shape a preset of BodySlide is. Outfit builder has this file too, so that both tools say the same.
//! It needs nothing but the standard library and what both have.
use crate::bodies;
use crate::form::{Parts, Point};
use std::collections::HashSet;

/// What the user reads for one part of a kind: `very-curvy` is "Very curvy". A kind starts with its largest part.
pub fn name_of(part: &str) -> String {
    let mut name = part.replace('-', " ");
    if let Some(first) = name.get(..1).map(str::to_uppercase) {
        name.replace_range(..1, &first);
    }
    name
}

/// With a comma between them.
pub type Words = &'static str;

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
    pub fn first(all: &[Self], kinds: &[(&'static str, Words)]) -> Option<&'static str> {
        Self::first_of(all, kinds).map(|(kind, _)| kind)
    }

    /// With the place of the text that says it.
    pub fn first_of(
        all: &[Self],
        kinds: &[(&'static str, Words)],
    ) -> Option<(&'static str, usize)> {
        let named = |(at, said): (usize, &Self)| {
            let kind = kinds.iter().find(|(_, words)| said.any(words));
            kind.map(|(kind, _)| (*kind, at))
        };
        all.iter().enumerate().find_map(named)
    }
}

/// The name first, since it says what somebody meant. Then the sliders for muscles, which do not make a body
/// much larger, then how large it is, then all other sliders, and last its file.
/// Gives the kind, like `athletic/toned`, and what says it. `sliders` are as BodySlide shows them for somebody heavy.
pub fn of(
    name: &str,
    file: &str,
    sliders: &[(String, f32)],
    build: Option<Build>,
) -> Option<(&'static str, &'static str)> {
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
        return Some((kind, "its name"));
    }
    if let Some(kind) = of_muscles(sliders) {
        return Some((kind, "its sliders"));
    }
    if let Some(build) = build {
        return Some((build.kind(), "its size"));
    }
    if let Some(kind) = of_sliders(sliders) {
        return Some((kind, "its sliders"));
    }
    Some((named(file)?, "its file"))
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
    pub fn kind(self) -> &'static str {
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

impl Build {
    /// How much more there is of the body in `now` than in `usual`, which has no preset. Both are somebody between
    /// slim and heavy, so that words can say what people get. `heavy` is the body itself, with its `triangles`.
    pub fn of(
        heavy: &[Point],
        triangles: &[[u16; 3]],
        [usual, now]: [&[Point]; 2],
        is_woman: bool,
    ) -> Option<Self> {
        let more = |[usual, now]: [f32; 2]| (now / usual - 1.) * 100.;
        let size = more([usual, now].map(|points| room(heavy, triangles, points)));
        let around = [usual, now].map(|points| around(heavy, points));
        let [chest, waist, hips] = [0, 1, 2].map(|at| {
            let around = more(around.map(|all| all[at]));
            if around.is_finite() { around } else { 0. }
        });
        let curves = if is_woman { chest.max(hips) } else { chest };
        size.is_finite().then_some(Self {
            size: size.round() as i32,
            waist: waist.round() as i32,
            curves: curves.round() as i32,
            is_man: !is_woman,
        })
    }
}

/// How wide and deep together the chest, the waist and the hips are, without the arms.
fn around(heavy: &[Point], points: &[Point]) -> [f32; 3] {
    const HEIGHTS: [[f32; 2]; 3] = [[0.76, 0.86], [0.64, 0.72], [0.48, 0.58]];
    // By where a point was before, so that a wide hip does not become an arm.
    let Some(parts) = Parts::of(heavy) else {
        return [0.; 3];
    };
    HEIGHTS.map(|[from, to]| {
        let usual = heavy.iter().zip(points);
        let here = usual.filter(|(usual, _)| {
            let up = parts.up(**usual);
            (from..to).contains(&up) && !parts.is_arm(**usual)
        });
        let edges = here.fold(
            [f32::MAX, f32::MIN, f32::MAX, f32::MIN],
            |edges, (_, now)| {
                let [left, right, back, front] = edges;
                [
                    left.min(now[0]),
                    right.max(now[0]),
                    back.min(now[1]),
                    front.max(now[1]),
                ]
            },
        );
        edges[1] - edges[0] + edges[3] - edges[2]
    })
}

/// The body is open at the neck, the hands and the feet. That is the same for all shapes.
fn room(heavy: &[Point], triangles: &[[u16; 3]], points: &[Point]) -> f32 {
    let count = points.len() as f32;
    let middle = [0, 1, 2].map(|i| heavy.iter().map(|p| p[i]).sum::<f32>() / count);
    let parts = triangles.iter().map(|corners| {
        let [a, b, c] = corners.map(|at| {
            let point = points[usize::from(at)];
            [0, 1, 2].map(|i| point[i] - middle[i])
        });
        a[0] * (b[1] * c[2] - b[2] * c[1])
            + a[1] * (b[2] * c[0] - b[0] * c[2])
            + a[2] * (b[0] * c[1] - b[1] * c[0])
    });
    parts.sum::<f32>().abs()
}
