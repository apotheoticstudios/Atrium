//! Chooses the set for each mesh and the preset for each body.
use crate::bodies::{self, Body, Sex};
use crate::project::{Preset, Project, Set, Slider, Via};
use std::collections::{BTreeMap, HashSet};

// Here, since `looks` uses this file too.
#[path = "types.rs"]
pub mod types;
use types::{Rule, TYPES, by_rules};

/// What the user decided. Empty at first, since most setups leave nothing to decide.
#[derive(Default)]
pub struct Answers {
    pub bodies: Vec<&'static Body>,
    /// `Mine` is for every body that has it, and `3BA=Mine` only for that one.
    pub presets: Vec<String>,
    /// Names of sets. Each one counts for its mesh.
    pub sets: Vec<String>,
    /// For all clothes that come in several versions, unless one of `sets` is about them.
    pub rules: Vec<Rule>,
    /// Meshes, as a plan names them, that are not built. So they stay as their mod made them.
    pub leave: Vec<String>,
    /// Not from the user: RaceMenu's BodyGen gives these their shape in the game.
    pub body_gen: Vec<Sex>,
    /// Not from the user: the presets of the last build that nobody chose.
    pub before: Vec<String>,
}

impl Answers {
    /// The presets for a body, first those that are only for it.
    fn presets<'a>(answers: &'a [String], body: &Body) -> Vec<&'a str> {
        let (mut own, mut all) = (Vec::new(), Vec::new());
        for answer in answers {
            let split = answer.split_once('=');
            match split.and_then(|(of, name)| Some((bodies::by_name(of)?, name))) {
                Some((of, name)) if of.name == body.name => own.push(name),
                Some(_) => (),
                None => all.push(answer.as_str()),
            }
        }
        [own, all].concat()
    }
}

/// What is taken if the user chooses nothing.
#[derive(Clone, Debug, PartialEq)]
pub struct Automatic {
    pub name: String,
    /// One short sentence. Without it, nothing told which one is right.
    pub why: Option<String>,
}

/// The name of a preset or a set, and its mod if that is known.
pub type Named = (String, Option<String>);

/// What is different in each of these names, such as "", "(HDT)" and "Short". Mods have the same
/// versions of many outfits, so a page can offer them for all at once.
pub fn versions(names: &[&str]) -> Vec<String> {
    let all: Vec<Vec<char>> = names
        .iter()
        .map(|name| name.trim().chars().collect())
        .collect();
    let Some(first) = all.first() else {
        return Vec::new();
    };
    let is_part = |name: &[char], at: usize| name.get(at).is_some_and(|c| c.is_alphanumeric());
    // Never within a word: "Short" and "Slim" are not "hort" and "lim", and "v.1" is one word.
    let within = |name: &[char], at: usize| {
        let is_dot = |at: usize| name.get(at) == Some(&'.');
        let [before, after] = [at.wrapping_sub(1), at].map(|at| is_part(name, at));
        before && (after || is_dot(at) && is_part(name, at + 1))
            || after && is_dot(at.wrapping_sub(1)) && is_part(name, at.wrapping_sub(2))
    };
    let splits = |at: usize| !all.iter().any(|name| within(name, at));
    let same = (0..first.len()).take_while(|at| all.iter().all(|n| n.get(*at) == first.get(*at)));
    let start = (0..=same.count()).rev().find(|at| splits(*at));
    let rest = all.iter().map(|name| &name[start.unwrap_or(0)..]);
    let rest: Vec<_> = rest.collect();
    // What all of them end with says nothing either, such as the body.
    let back = |name: &[char], at: usize| name.len().checked_sub(at).map(|at| name[at]);
    let least = rest.iter().map(|name| name.len()).min().unwrap_or(0);
    let same = |at: &usize| rest.iter().all(|n| back(n, *at) == back(rest[0], *at));
    let same = (1..=least).take_while(same).count();
    let splits = |at: &usize| !rest.iter().any(|name| within(name, name.len() - at));
    let end = (0..=same).rev().find(splits).unwrap_or(0);
    let short = |end: usize| -> Vec<_> {
        let text = |name: &&[char]| name[..name.len() - end].iter().collect::<String>();
        let all = rest.iter().map(text);
        all.map(|name| name.trim_matches([' ', '-', '_']).to_owned())
            .collect()
    };
    let differ = |all: &Vec<String>| all.iter().collect::<HashSet<_>>().len() == all.len();
    let whole = || names.iter().map(|name| (*name).to_owned()).collect();
    let mut all = [end, 0].into_iter().map(short);
    all.find(differ).unwrap_or_else(whole)
}

/// Several sets that make the same mesh and fit equally well.
#[derive(Debug)]
pub struct Choice {
    pub mesh: String,
    /// With their mods.
    pub sets: Vec<Named>,
    /// The mesh that each of them starts from, by its path in Data. Only if it is there.
    pub shapes: Vec<(String, String)>,
    pub chosen: String,
    pub automatic: Automatic,
}

/// A set that is built although something can be wrong with it, or something else to look at.
#[derive(Debug)]
pub struct Doubt {
    pub name: String,
    pub why: String,
    /// If it is a set, what it makes.
    pub mesh: Option<String>,
}

/// A mesh that stays as its mod made it.
#[derive(Debug)]
pub struct Left {
    /// In the spelling of the answer, so that a page finds it again.
    pub mesh: String,
    /// The one that would be built comes first, with its mod.
    pub sets: Vec<Named>,
    /// Its mod brings no finished mesh, so nobody sees it in the game.
    pub bare: bool,
}

#[derive(Debug)]
pub struct Build {
    pub body: &'static Body,
    pub preset: Preset,
    /// The one for clothes, if that is another one.
    pub worn: Option<Preset>,
    pub automatic: Automatic,
    /// All presets that fit this body, with their mods.
    pub presets: Vec<Named>,
    /// Those of them that come with another one for clothes, and its name.
    pub pairs: Vec<(String, String)>,
    pub sets: Vec<Set>,
    /// Sliders that start elsewhere in some of the sets, with the values of the body.
    pub starts: Vec<Slider>,
    /// The body has more sliders from an add-on, and its clothing needs them too.
    pub extended: bool,
}

impl Build {
    /// Whether a set has the preset for clothes, and not the one of the body.
    pub fn is_worn(&self, set: &Set) -> bool {
        self.worn.is_some() && !is_bare(set)
    }

    pub fn preset_of(&self, set: &Set) -> &Preset {
        let worn = self.worn.as_ref().filter(|_| self.is_worn(set));
        worn.unwrap_or(&self.preset)
    }
}

#[derive(Debug, Default)]
pub struct Plan {
    /// The bodies to choose from, for women and for men.
    pub installed: [Vec<&'static str>; 2],
    /// Which of them is taken without an answer, if there are several.
    pub automatic: [Option<Automatic>; 2],
    pub builds: Vec<Build>,
    pub choices: Vec<Choice>,
    /// How many of these come both with and without each of `TYPES`.
    pub types: [usize; TYPES.len()],
    pub guessed: Vec<Doubt>,
    /// Meshes that only have sets for other bodies, with these sets.
    pub without: Vec<(String, Vec<String>)>,
    /// Bodies for which the clothes of the game itself have no version.
    pub without_game: Vec<&'static str>,
    /// BodySlide is there, and new enough.
    pub body_slide: bool,
    /// Meshes that the user does not want to be built.
    pub left: Vec<Left>,
    /// Sets for the body itself that name none we know. Nothing says what clothing it can use.
    pub unknown_bodies: Vec<String>,
    /// Meshes for children. Never built.
    pub children: Vec<String>,
}

/// `shaped_in_game`: another mod adds its shapes to the mesh, so the mesh must not have one yet.
pub fn plan(project: &Project, answers: &Answers, shaped_in_game: bool) -> Plan {
    let mut plan = Plan::default();
    let mut wanted = Vec::new();
    for (at, sex) in [Sex::Female, Sex::Male].into_iter().enumerate() {
        let answer = answers.bodies.iter().copied().find(|b| b.sex == sex);
        let installed = installed(project, sex);
        // It can be from the time of another body. For one that is not known it has to count.
        let unknown = installed.is_empty() && own_meshes(project, sex).next().is_some();
        let answer = answer.filter(|b| unknown || installed.contains(b));
        plan.installed[at] = installed.iter().map(|b| b.name).collect();
        let first = if installed.len() > 1 {
            let (body, automatic) = one_of(project, sex, &installed);
            plan.automatic[at] = Some(automatic);
            Some(body)
        } else {
            installed.first().copied()
        };
        wanted.extend(answer.or(first));
    }
    // These stand beside the others, so they are never a question.
    let bodies = project
        .sets
        .iter()
        .filter(|s| is_body(s) && !for_children(s));
    for body in bodies.filter_map(own_folder) {
        if !wanted.contains(&body) {
            wanted.push(body);
        }
    }

    let sliders: Vec<_> = wanted.iter().map(|body| sliders(project, body)).collect();

    let mut meshes: BTreeMap<String, Vec<&Set>> = BTreeMap::new();
    for set in &project.sets {
        meshes.entry(set.key()).or_default().push(set);
    }
    let mut chosen: Vec<Vec<Set>> = vec![Vec::new(); wanted.len()];
    for (key, sets) in &meshes {
        // Beside "robef" or "robe_f", "robe" is the one for men.
        let twins = [format!("{key}f"), format!("{key}_f")];
        let has_twin = twins.iter().any(|twin| meshes.contains_key(twin));
        if sets.iter().any(|s| for_children(s)) {
            plan.children.push(sets[0].output.clone());
            continue;
        }
        let names = || sets.iter().map(|s| s.name.clone());
        let same = |mesh: &&String| mesh.to_lowercase() == sets[0].key();
        let leave = answers.leave.iter().find(same);
        let left = |mesh: &String, first: &Set| {
            let mut sets: Vec<_> = sets
                .iter()
                .map(|s| (s.name.clone(), mod_of(project, s)))
                .collect();
            sets.sort_by_key(|(name, _)| *name != first.name);
            Left {
                mesh: mesh.clone(),
                sets,
                bare: false,
            }
        };
        let ranked: Vec<_> = sets
            .iter()
            .filter_map(|set| {
                // One without its files cannot be built, so any other that fits is better. But the
                // body is never one that the clothing was not made for.
                let gone = project.shapes(set).is_some_and(|file| !file.is_file());
                let gone = gone && !is_body(set);
                Some((
                    (
                        gone,
                        rank(set, &wanted, &sliders, has_twin)?,
                        is_reference(set),
                    ),
                    *set,
                ))
            })
            .collect();
        let Some(&(best, first)) = ranked.iter().min_by_key(|(rank, _)| *rank) else {
            if let Some(mesh) = leave {
                plan.left.push(left(mesh, sets[0]));
            } else if is_body(sets[0]) && sets.iter().all(|set| bodies_of(set).is_empty()) {
                plan.unknown_bodies.extend(names());
            } else {
                plan.without
                    .push((sets[0].output.clone(), names().collect()));
            }
            continue;
        };
        let equal: Vec<_> = ranked
            .iter()
            .filter(|(r, _)| *r == best)
            .map(|(_, s)| *s)
            .collect();
        let (mut set, mut choice) = (first, None);
        if equal.len() > 1 {
            // The body is no clothing.
            let rules = if is_body(first) { &[] } else { &*answers.rules };
            let (own, why) = pick(project, &equal, rules);
            // An old answer can be from the time of another body, so it only counts between equals.
            let mut answers = equal.iter().filter(|s| answers.sets.contains(&s.name));
            set = answers.next().unwrap_or(&own);
            let sets = equal.iter().map(|s| (s.name.clone(), mod_of(project, s)));
            let shapes = equal.iter();
            let shapes = shapes.filter_map(|s| Some((s.name.clone(), project.starts_from(s)?)));
            choice = Some(Choice {
                mesh: set.output.clone(),
                sets: sets.collect(),
                shapes: shapes.collect(),
                chosen: set.name.clone(),
                automatic: Automatic {
                    name: own.name.clone(),
                    why,
                },
            });
        }
        if let Some(mesh) = leave {
            plan.left.push(left(mesh, set));
            continue;
        }
        if choice.is_some() && !is_body(first) {
            for ((kind, _), count) in TYPES.iter().zip(&mut plan.types) {
                *count += usize::from(kind.split(project, &equal).is_some());
            }
        }
        plan.choices.extend(choice);
        let doubt = if best.1.0 == UNKNOWN {
            Some(UNSURE)
        } else {
            let why = "its slider files are missing, so its shape cannot change";
            // One without its mesh is not built at all, and in another list.
            let is_there = || project.shapes(set).is_none_or(|file| file.is_file());
            (set.stiff && !is_creature(set) && is_there()).then_some(why)
        };
        plan.guessed.extend(doubt.map(|why| Doubt {
            name: set.name.clone(),
            why: why.into(),
            mesh: Some(set.output.clone()),
        }));
        let mut set = set.clone();
        if best.1.0 >= VIA {
            set.via = via(&set, &wanted, &sliders).map(|(_, via)| via);
        }
        chosen[best.1.1].push(set);
    }

    for (body, sets) in wanted.into_iter().zip(chosen) {
        if sets.is_empty() {
            continue;
        }
        let shaped_in_game = shaped_in_game || answers.body_gen.contains(&body.sex);
        let shape = preset(project, answers, body, shaped_in_game);
        let shape = shape.unwrap_or_else(|| {
            if !shaped_in_game {
                let why = "no preset fits this body, so it keeps its default shape";
                plan.guessed.push(Doubt {
                    name: body.name.into(),
                    why: why.into(),
                    mesh: None,
                });
            }
            let plain = Preset::plain();
            let why = if shaped_in_game {
                IN_THE_GAME
            } else {
                "No preset fits this body"
            };
            let automatic = Automatic {
                name: plain.name.clone(),
                why: Some(why.into()),
            };
            Shape {
                presets: vec![(plain.name.clone(), None)],
                preset: plain,
                worn: None,
                automatic,
                pairs: Vec::new(),
            }
        });
        plan.builds.push(Build {
            starts: starts(body, &sets),
            extended: sets
                .iter()
                .any(|s| is_body(s) && project.extended.contains(&s.name)),
            body,
            preset: shape.preset,
            worn: shape.worn,
            automatic: shape.automatic,
            presets: shape.presets,
            pairs: shape.pairs,
            sets,
        });
    }
    plan
}

fn mod_of(project: &Project, set: &Set) -> Option<String> {
    project.owner(&set.path).map(|own| own.name.clone())
}

/// One of several sets for the same mesh, and what told it.
fn pick<'a>(project: &Project, all: &[&'a Set], rules: &[Rule]) -> (&'a Set, Option<String>) {
    let equal = &*by_rules(project, all, rules);
    if equal.len() == 1 && all.len() > 1 {
        return (equal[0], Some("Chosen by your rules in General".into()));
    }
    let by_user = equal
        .iter()
        .find(|s| project.chosen.get(&s.key()) == Some(&s.name));
    if let Some(set) = by_user {
        return (set, Some(LAST.into()));
    }
    let installed = |sets: &[&'a Set]| {
        let set = project.installed(sets)?;
        Some((set, Some("The installed version".into())))
    };
    // Mods for sliders often bring bodies too, which nobody wants in place of the own one.
    if let Some(found) = installed(equal).filter(|_| is_body(equal[0])) {
        return found;
    }
    // Whoever installs clothing for the own body later wants that, also if it comes without a mesh.
    let place = |set: &&Set| project.owner(&set.path).map(|own| own.place);
    let last = equal.iter().map(place).max().flatten();
    let of_last: Vec<_> = equal.iter().copied().filter(|s| place(s) == last).collect();
    let name = |set| mod_of(project, set).unwrap_or_default();
    match of_last[..] {
        [only] => {
            let why = format!("From {}, the last of these mods in your list", name(only));
            (only, Some(why))
        }
        _ => {
            // Only the mesh tells it: in some mods, "(HDT)" means older physics.
            let (with, without): (Vec<_>, Vec<_>) =
                of_last.iter().partition(|s| project.needs_physics(s));
            let fit = if project.physics { with } else { without };
            let fit = if fit.is_empty() { of_last.clone() } else { fit };
            let why = if project.physics {
                "With physics, since Faster HDT-SMP is installed"
            } else {
                "Without physics, since that needs Faster HDT-SMP"
            };
            let is_told = fit.len() == 1 && of_last.len() > 1;
            let told = is_told.then(|| (fit[0], Some(why.to_owned())));
            // Whoever installed clothes without physics can lack the other files for it. But without
            // FSMP nothing with physics can move.
            let first = if project.physics {
                installed(&of_last).or(told)
            } else {
                told.or_else(|| installed(&fit))
            };
            // What the others have more often stands behind the name: "Robe (Long)".
            let plainest = fit.iter().min_by_key(|s| s.name.chars().count());
            first.unwrap_or((plainest.unwrap_or(&equal[0]), None))
        }
    }
}

/// One of several bodies that do not belong together.
fn one_of(project: &Project, sex: Sex, installed: &[&'static Body]) -> (&'static Body, Automatic) {
    let body = |set: &Set| {
        let own = bodies_of(set);
        installed.iter().copied().find(|b| own.contains(b))
    };
    let sets: Vec<_> = own_meshes(project, sex)
        .filter(|s| body(s).is_some())
        .collect();
    let (set, why) = pick(project, &sets, &[]);
    let body = body(set).unwrap_or(installed[0]);
    let name = body.name.into();
    (body, Automatic { name, why })
}

/// The sets for the body itself, whichever it is.
fn own_meshes(project: &Project, sex: Sex) -> impl Iterator<Item = &Set> {
    let mesh = match sex {
        Sex::Female => "\\femalebody",
        Sex::Male => "\\malebody",
    };
    let own =
        move |s: &&Set| s.key().ends_with(mesh) && own_folder(s).is_none() && !for_children(s);
    project.sets.iter().filter(own)
}

/// The bodies whose own mesh can be built.
fn installed(project: &Project, sex: Sex) -> Vec<&'static Body> {
    let mut files: BTreeMap<&str, Vec<&'static Body>> = BTreeMap::new();
    for set in own_meshes(project, sex) {
        let bodies = bodies_of(set).into_iter().filter(|b| b.sex == sex);
        files.entry(&set.file).or_default().extend(bodies);
    }
    let files: Vec<_> = files.into_values().map(without_bases).collect();
    // A mod that changes bodies often has a version for each. Such a file does not tell which
    // one is installed, so it only counts if there is nothing else.
    let of_one: Vec<_> = files
        .iter()
        .filter(|bodies| bodies.len() == 1)
        .flatten()
        .collect();
    let all = if of_one.is_empty() {
        files.iter().flatten().collect()
    } else {
        of_one
    };
    without_bases(all.into_iter().copied().collect())
}

/// Each body once. A body that another one is made from does not count, because it has to be
/// installed with it.
fn without_bases(mut bodies: Vec<&'static Body>) -> Vec<&'static Body> {
    bodies.sort_by_key(|b| b.name);
    bodies.dedup();
    let all = bodies.clone();
    bodies.retain(|b| !all.iter().any(|other| other.also.contains(&b.name)));
    bodies
}

fn for_children(set: &Set) -> bool {
    [&set.name, &set.file, &set.output]
        .into_iter()
        .chain(&set.groups)
        .any(|text| bodies::is_for_children(text))
}

/// UBE has races of its own, for women and for men, and all their meshes are in its own folder.
fn own_folder(set: &Set) -> Option<&'static Body> {
    let men = || sex(&format!("{}\\{}", set.name, set.output)) == Some(Sex::Male);
    let ube = format!("\\{}", set.key()).contains("\\!ube\\");
    ube.then(|| bodies::by_name(if men() { "UBE (men)" } else { "UBE" }))?
}

/// COCO's body comes in two shapes, and often only the letter tells which: "[COCO 3BBB V6]Body_A"
/// is the one of CBBE, "Body_B" that of UNP. Its clothing names the body like any other.
fn coco(set: &Set) -> Option<&'static Body> {
    let name = set.name.to_lowercase();
    let skin = format!("\\{}", set.key()).contains("\\actors\\character\\");
    let unp = name.contains("unp") || bodies::words(&set.name).iter().any(|word| word == "b");
    let shape = if unp { "COCO (UNP)" } else { "COCO (CBBE)" };
    (skin && name.contains("coco")).then(|| bodies::by_name(shape))?
}

/// The one of UBE is called "femalebody_tangent".
pub fn is_body(set: &Set) -> bool {
    let key = set.key();
    let file = key.rsplit('\\').next().unwrap_or_default();
    file.starts_with("femalebody") || file.starts_with("malebody")
}

/// The body, or its hands and feet, which have to meet it.
fn is_bare(set: &Set) -> bool {
    is_body(set) || set.key().contains("\\character assets\\")
}

/// Made to fit clothing on. It has the name of the real body, but no skin, so in the game it cannot
/// be seen.
fn is_reference(set: &Set) -> bool {
    let words = bodies::words(&set.name);
    words
        .iter()
        .any(|word| word == "ref" || word == "reference")
}

/// The name of a set says the most. Its groups often list more bodies than it was made for, so
/// that their presets are offered. What is inside can be left from the body it was made from.
fn bodies_of(set: &Set) -> Vec<&'static Body> {
    if let Some(body) = own_folder(set).or_else(|| coco(set)) {
        return vec![body];
    }
    let sources = [
        bodies::named_in(&set.name),
        all_in(&set.groups),
        bodies::named_in(&set.file),
        all_in(&set.inside),
    ];
    let mut named = sources.into_iter().filter(|bodies| !bodies.is_empty());
    named.next().unwrap_or_default()
}

fn all_in(texts: &[String]) -> Vec<&'static Body> {
    texts
        .iter()
        .flat_map(|text| bodies::named_in(text))
        .collect()
}

/// The names of the sliders that a body has.
fn sliders<'a>(project: &'a Project, body: &'static Body) -> HashSet<&'a str> {
    let own = |set: &&Set| is_body(set) && bodies_of(set).contains(&body);
    let all = project.sets.iter().filter(own).flat_map(|s| &s.sliders);
    all.filter(|s| s.shapes).map(|s| &*s.name).collect()
}

/// These have nearly all sliders of CBBE too, so what is made for CBBE looks as if it was for them.
const NO_PROOF: &[&str] = &["BHUNP", "UNP", "COCO (UNP)"];

/// How many sliders of a set a body has, if that is at least half of them. Clothing gets the sliders
/// of the body that it was made for.
fn shared(set: &Set, own: &HashSet<&str>) -> Option<usize> {
    let all = set.sliders.iter().filter(|s| s.shapes);
    let shared = all.clone().filter(|s| own.contains(&*s.name)).count();
    (shared > 0 && shared * 2 >= all.count()).then_some(shared)
}

/// Why an outfit has to be looked at if nothing tells for which body it is.
pub const UNSURE: &str = "its files do not say which body it is for";

/// Behind every set that names its body.
const UNKNOWN: usize = VIA - 1;
/// It names none either, but its sliders tell.
const BY_SLIDERS: usize = UNKNOWN - 1;

/// A shape that the bodies for women have in common, and the sliders for it in the two families, CBBE
/// and UNP. With these, the skin of 3BA and the one of BHUNP are 1.4 mm apart on average, for somebody
/// slim and for somebody heavy.
const COMMON: [(&str, &[&str]); 2] = [
    ("CBBE", &["7B Lower", "7B Upper"]),
    ("UNP", &["7B Bombshell High"]),
];
/// The bodies with this shape. Others can have sliders with these names too, but other bones.
const RELATED: [&str; 4] = ["CBBE", "3BA", "BHUNP", "UNP"];
/// Made for another one of these bodies. Anything that was made for the own one is better. And without
/// these sliders it is the next number.
const VIA: usize = usize::MAX - 1;

/// Which sliders give something the shape that all these bodies have, and the family that has them. An
/// outfit only has those that move it.
pub fn common(has: impl Fn(&str) -> bool) -> Option<(&'static str, &'static [&'static str])> {
    let mut all = COMMON.into_iter();
    all.find(|(_, sliders)| sliders.iter().any(|name| has(name)))
}

/// The way to one of the wanted bodies, for a set that was made for another.
fn via(set: &Set, wanted: &[&'static Body], sliders: &[HashSet<&str>]) -> Option<(usize, Via)> {
    let bodies = bodies_of(set);
    let is_related = |body: &&Body| RELATED.contains(&body.name);
    // Hands and feet are parts of a body too.
    let is_body = is_body(set) || set.key().contains("\\character assets");
    if set.odd || set.stiff || is_body || !bodies.iter().all(is_related) {
        return None;
    }
    let own = set.sliders.iter().filter(|own| own.shapes);
    let own: HashSet<_> = own.map(|own| &*own.name).collect();
    let named = bodies.first().map(|body| (body.name, &[][..]));
    let way = common(|name| own.contains(name)).or(named)?;
    let mut all = wanted.iter().zip(sliders);
    let at = all.position(|(body, own)| {
        // If no name says for whom it is, its sliders do.
        let other = common(|name| own.contains(name));
        is_related(body) && other.is_some_and(|other| !bodies.is_empty() || other != way)
    });
    let via = Via {
        from: bodies.first().map_or(way.0, |body| body.name),
        sliders: way.1,
        fit: None,
    };
    Some((at?, via))
}

/// How well a set fits that was made for another body.
fn by_way((at, via): (usize, Via)) -> (usize, usize) {
    (VIA + usize::from(via.sliders.is_empty()), at)
}

/// How well a set fits, 0 is best, and for which of the wanted bodies. `None` if it fits none.
fn rank(
    set: &Set,
    wanted: &[&'static Body],
    sliders: &[HashSet<&str>],
    has_twin: bool,
) -> Option<(usize, usize)> {
    let bodies = bodies_of(set);
    if bodies.is_empty() {
        if is_creature(set) {
            return (!wanted.is_empty()).then_some((0, 0));
        }
        if let Some(way) = via(set, wanted, sliders) {
            return Some(by_way(way));
        }
        let most = |sex| {
            let own = wanted
                .iter()
                .zip(sliders)
                .filter(|(body, _)| body.sex == sex);
            own.filter_map(|(_, own)| shared(set, own)).max()
        };
        let [women, men] = [Sex::Female, Sex::Male].map(|sex| most(sex).unwrap_or(0));
        let by_sliders = |more| {
            if women > men + more {
                Some(Sex::Female)
            } else {
                (men > women + more).then_some(Sex::Male)
            }
        };
        let named = sex(&format!("{}\\{}", set.name, set.output));
        let named = named.or(has_twin.then_some(Sex::Male));
        // A preset only moves the sliders that a set has. So many of them say more than a name, such
        // as "GangMen" for a costume, but a few can have the same name by chance.
        let sex = by_sliders(9).or(named).or(by_sliders(0));
        let only = (sex.is_none() && wanted.len() == 1).then_some(0);
        // Most clothing that says nothing at all is for women.
        let sex = sex.unwrap_or(Sex::Female);
        let at = wanted.iter().position(|b| b.sex == sex).or(only)?;
        let is_proof = shared(set, &sliders[at]).is_some() && !NO_PROOF.contains(&wanted[at].name);
        return Some((if is_proof { BY_SLIDERS } else { UNKNOWN }, at));
    }
    let fits = |body: &&'static Body| fitting(body).position(|b| bodies.contains(&b));
    wanted
        .iter()
        .enumerate()
        .filter_map(|(at, body)| Some((fits(body)?, at)))
        .min()
        .or_else(|| via(set, wanted, sliders).map(by_way))
}

/// The body itself, then those whose clothing it can use.
fn fitting(body: &'static Body) -> impl Iterator<Item = &'static Body> {
    std::iter::once(body).chain(body.also.iter().filter_map(|name| bodies::by_name(name)))
}

const CLOTHING: &[&str] = &[
    "armor",
    "body",
    "boots",
    "clothes",
    "cuirass",
    "gauntlets",
    "gloves",
    "outfit",
    "robe",
    "robes",
    "shoes",
    "torso",
];

/// For whom the name or the mesh says that it is. `None` if they say nothing, or both.
pub fn sex(text: &str) -> Option<Sex> {
    let (words, lower) = (bodies::words(text), text.to_lowercase());
    let alone = |all: &[&str]| words.iter().any(|word| all.contains(&word.as_str()));
    // As Skyrim itself does it: "outfitm", "body1f", and "bodymak" or "cuirassak" for men with a tail.
    let ends = |end: &str| {
        let mut names = words.iter().filter_map(|word| word.strip_suffix(end));
        names.any(|name| {
            let name = name.trim_end_matches(char::is_numeric);
            CLOTHING.iter().any(|kind| name.ends_with(kind))
        })
    };
    let women = lower.contains("female") || alone(&["f", "women"]) || ends("f");
    // As in "malebody", but not as in "female" or "Maleficent".
    let rest = lower.replace("female", "").replace("malefic", "");
    let men = rest.contains("male")
        || alone(&["m", "men"])
        || ["m", "mak", "ak"].iter().any(|end| ends(end));
    match (women, men) {
        (true, false) => Some(Sex::Female),
        (false, true) => Some(Sex::Male),
        _ => None,
    }
}

/// Much clothing for men was made for an older HIMBO with more muscles. Its sliders still start there,
/// so without this it is larger than the body. A preset moves the sliders of one name in all sets, so
/// one that does something else in any of them is left alone.
fn starts(body: &Body, sets: &[Set]) -> Vec<Slider> {
    let mut wanted: BTreeMap<&str, &Slider> = BTreeMap::new();
    let (mut odd, mut other) = (HashSet::new(), HashSet::new());
    let of_body = sets.iter().filter(|s| body.sex == Sex::Male && is_body(s));
    for slider in of_body.flat_map(|s| &s.sliders) {
        if *wanted.entry(&slider.name).or_insert(slider) != slider {
            other.insert(&*slider.name);
        }
    }
    for slider in sets.iter().flat_map(|s| &s.sliders) {
        let name = &*slider.name;
        match wanted.get(name) {
            Some(_) if !slider.shapes => other.insert(name),
            Some(own) if own.start != slider.start => odd.insert(name),
            _ => false,
        };
    }
    wanted.retain(|name, _| odd.contains(name) && !other.contains(name));
    wanted.into_values().cloned().collect()
}

/// Draugr, horses and dragons have the same shape with every body.
fn is_creature(set: &Set) -> bool {
    let key = format!("\\{}", set.key());
    key.contains("\\actors\\") && !key.contains("\\actors\\character")
}

const IN_THE_GAME: &str = "Shapes are applied in the game";
const LAST: &str = "Last used in BodySlide";

/// CBBE and others bring some shapes twice, such as "CBBE Curvy" and "CBBE Curvy (Outfit)". This is
/// what both are called, and whether it is the one for clothes.
fn pair(name: &str) -> (String, bool) {
    const ENDS: [&str; 7] = [
        "outfit", "outfits", "clothes", "clothed", "nude", "naked", "body",
    ];
    let name = name.trim().to_lowercase();
    let (all, last) = name
        .trim_end_matches([')', ']'])
        .rsplit_once([' ', '(', '[', '-', '_'])
        .unwrap_or_default();
    let all = all.trim_end_matches([' ', '(', '[', '-', '_']);
    match ENDS.iter().position(|end| *end == last) {
        Some(at) if !all.is_empty() => (all.to_owned(), at < 4),
        _ => (name, false),
    }
}

/// What `preset` finds for a body.
struct Shape {
    preset: Preset,
    worn: Option<Preset>,
    /// The one that it has without an answer.
    automatic: Automatic,
    /// All that fit, with their mods.
    presets: Vec<Named>,
    pairs: Vec<(String, String)>,
}

/// The preset for a body. `None` if none fits.
fn preset(
    project: &Project,
    answers: &Answers,
    body: &'static Body,
    shaped_in_game: bool,
) -> Option<Shape> {
    let zeroed = |preset: &Preset| preset.plain || preset.name.to_lowercase().contains("zero");
    let rank = |preset: &&Preset| {
        let own = format!("{} {}", preset.set, preset.name);
        let all = format!("{own} {}", preset.groups.join(" "));
        if body.name.starts_with("COCO") && all.to_lowercase().contains("coco") {
            return Some(0);
        }
        let mut named = all_in(&preset.groups);
        if named.is_empty() {
            named = bodies::named_in(&own);
        }
        // Women and men of UBE start from the same shape, and only a word tells whose preset it is.
        let words = bodies::words(&all);
        let for_men = words.iter().any(|word| word == "male" || word == "men");
        let body = match body.name {
            "UBE" if for_men => return None,
            "UBE (men)" if for_men || zeroed(preset) => bodies::by_name("UBE")?,
            _ => body,
        };
        fitting(body).position(|b| named.contains(&b))
    };
    let mut fit: Vec<_> = project
        .presets
        .iter()
        .filter(|p| rank(p).is_some())
        .collect();
    fit.sort_by_key(rank);
    // Not even the user can choose another one then, since it is most likely a choice from before.
    fit.retain(|p| !shaped_in_game || zeroed(p));
    // Of two with the same name, nobody could choose the second.
    let mut names = HashSet::new();
    fit.retain(|p| names.insert(&p.name));

    let own = |preset: &Preset| project.owner(&preset.file);
    let worn: Vec<_> = fit.iter().copied().filter(|p| pair(&p.name).1).collect();
    let worn_of = |preset: &Preset| {
        let (name, is_worn) = pair(&preset.name);
        let same_mod = |p: &Preset| own(p).map(|m| m.place) == own(preset).map(|m| m.place);
        let mut all = worn.iter().copied();
        all.find(|p| !is_worn && pair(&p.name).0 == name && same_mod(p))
    };
    let pairs = fit.iter().filter_map(|p| Some((*p, worn_of(p)?)));
    let pairs: Vec<(&Preset, &Preset)> = pairs.collect();
    // Nobody has to know that there are two, but whoever chose this one keeps it.
    let asked = Answers::presets(&answers.presets, body);
    let chosen = asked
        .iter()
        .find_map(|name| fit.iter().find(|p| p.name == *name));
    let chosen = chosen.copied();
    fit.retain(|p| chosen == Some(*p) || !pairs.iter().any(|(_, worn)| worn == p));
    let bodies = project.sets.iter().filter(|s| is_body(s));
    let bodies: HashSet<_> = bodies
        .filter_map(|s| project.owner(&s.path))
        .map(|m| m.place)
        .collect();
    let with_body = |preset: &Preset| own(preset).is_some_and(|m| bodies.contains(&m.place));
    let last = |preset: &Preset| {
        let is_last = |p: &Preset| project.last_preset.as_ref() == Some(&p.name);
        !shaped_in_game && (is_last(preset) || worn_of(preset).is_some_and(is_last))
    };
    let before = Answers::presets(&answers.before, body);
    let all = fit
        .iter()
        .filter(|p| !pairs.iter().any(|(_, worn)| worn == *p));
    let first = *all.min_by_key(|p| {
        // BodySlide saves the first in its list if nobody chooses one, and that is often one without
        // a shape.
        let zeroed = zeroed(p);
        let not_before = !before.contains(&&*p.name);
        (
            zeroed,
            with_body(p),
            !last(p),
            rank(p),
            not_before,
            p.name.to_lowercase(),
        )
    })?;
    let why = match own(first) {
        _ if shaped_in_game => IN_THE_GAME.into(),
        _ if last(first) => LAST.into(),
        Some(_) if with_body(first) => "Comes with the body".into(),
        Some(own) => format!("From {}", own.name),
        None if fit.len() == 1 => "The only preset for this body".into(),
        None => "The first preset for this body".into(),
    };
    let preset = chosen.unwrap_or(first);
    let automatic = Automatic {
        name: first.name.clone(),
        why: Some(why),
    };
    let all = fit
        .iter()
        .map(|p| (p.name.clone(), own(p).map(|own| own.name.clone())));
    let names = pairs
        .iter()
        .map(|(p, worn)| (p.name.clone(), worn.name.clone()));
    Some(Shape {
        preset: preset.clone(),
        worn: worn_of(preset).cloned(),
        automatic,
        presets: all.collect(),
        pairs: names.collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shape_for_clothes_has_the_name_of_the_other_one() {
        let of = |name, all: &str, worn| assert_eq!(pair(name), (all.to_owned(), worn), "{name}");
        of("CBBE Curvy", "cbbe curvy", false);
        of("CBBE Curvy (Outfit)", "cbbe curvy", true);
        of("Curvy+ - Clothed", "curvy+", true);
        of("Curvy+ [Nude]", "curvy+", false);
        of("Fern_Body", "fern", false);
        // These are names of their own.
        of("Outfit", "outfit", false);
        of("(Outfit)", "(outfit)", false);
        of("My Outfits 2", "my outfits 2", false);
        of("", "", false);
    }

    #[test]
    fn reads_for_whom_clothing_is() {
        for (text, expected) in [
            ("clothes\\fine\\outfitm", Some(Sex::Male)),
            ("armor\\bandit\\body1mAK", Some(Sex::Male)),
            ("armor\\iron\\male\\cuirass", Some(Sex::Male)),
            ("armor\\steel\\cuirassak", Some(Sex::Male)),
            ("armor\\bandit\\bootsmak", Some(Sex::Male)),
            ("clothes\\farm\\glovesf", Some(Sex::Female)),
            ("clothes\\farm\\cloak", None),
            ("armor\\hide\\cuirassf", Some(Sex::Female)),
            ("armor\\hide\\f\\cuirass", Some(Sex::Female)),
            ("armor\\iron\\armorm", Some(Sex::Male)),
            ("clothes\\blue\\clothesf", Some(Sex::Female)),
            ("clothes\\blue\\robem", Some(Sex::Male)),
            ("clothes\\blue\\robesf_01", Some(Sex::Female)),
            ("clothes\\blue\\torsom", Some(Sex::Male)),
            ("Boots for women", Some(Sex::Female)),
            ("Boots for men", Some(Sex::Male)),
            ("clothes\\uniform", None),
            ("clothes\\outfitm and outfitf", None),
            ("clothes\\robes", None),
        ] {
            assert_eq!(sex(text), expected, "{text}");
        }
    }

    #[test]
    fn versions_are_what_is_different_in_the_names() {
        let is = |names: &[&str], expected: &[&str]| assert_eq!(versions(names), expected);
        is(&["Collar(HDT)", "Collar"], &["(HDT)", ""]);
        is(
            &["Robe - Short", "Robe - Slim ", "Robe"],
            &["Short", "Slim", ""],
        );
        is(&["Belly", "Belly-VoreOnly"], &["", "VoreOnly"]);
        is(&["Body Nude HDT ", "Body Nude"], &["HDT", ""]);
        is(&["Iron 3BA", "Iron 3BAv2"], &["3BA", "3BAv2"]);
        is(&["Suit B v.1 CBBE", "Suit B v.2 CBBE"], &["v.1", "v.2"]);
        is(&["Robe HDT 3BA", "Robe 3BA"], &["HDT", ""]);
        is(
            &["Boots (Long Heels)", "Boots (Short)"],
            &["Long Heels", "Short"],
        );
        is(
            &["Hat Red_CBBE", "Hat_Red_CBBE"],
            &["Hat Red_CBBE", "Hat_Red_CBBE"],
        );
        is(&["\u{53d8}\u{8eab} A", "\u{53d8}\u{8eab} B"], &["A", "B"]);
        is(&["Iron", "Steel"], &["Iron", "Steel"]);
        is(&["", "A"], &["", "A"]);
        is(&[], &[]);
    }
}
