//! The list for our own engine in the game: who gets what, already decided.
//!
//! It names each NPC who is surely an adult, also those without a look, and the engine touches
//! nobody else. So who is left out is decided here, with all tests, and not in the game.
use crate::dice::{Share, another, dice, one_of};
use crate::others::{Others, SkinRule};
use crate::paints::{Area, Paints, sexes_of};
use crate::rules::{Kept, Rules, Sex, Source, is_old, is_person, lists, sex};
use crate::shapes::Slider;
use crate::skins::{Skin, people_of};
use crate::write::no_such;
use atrium_plugins::{Game, Id, Npc, Part};
use shared::person::several_records;
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::{fs, io, slice};

/// The engine refuses a list with another first line.
const FIRST_LINE: &str = "Atrium looks 3";
/// Two people with one shape are not the same: by up to so many of 100 they have it as if they were slimmer or
/// heavier than they are.
const VARY: u8 = 15;
pub const ENGINE: &str = "SKSE\\Plugins\\AtriumLooks.dll";
const LIST: &str = "SKSE/Plugins/AtriumLooks.txt";
/// Name and sliders of the presets, for women and for men.
pub type Shapes = [Vec<(String, Vec<Slider>)>; 2];

/// The numbers of those that are used, in the order of their first use.
#[derive(Default)]
struct Used(Vec<usize>, HashMap<usize, usize>);

impl Used {
    fn numbers(&mut self, all: &[usize]) -> String {
        let mut text = String::new();
        for at in all {
            let number = self.1.entry(*at).or_insert_with(|| {
                self.0.push(*at);
                self.0.len() - 1
            });
            let comma = if text.is_empty() { "" } else { "," };
            let _ = write!(text, "{comma}{number}");
        }
        if text.is_empty() { "-".into() } else { text }
    }

    /// With how much each is, if they differ.
    fn shares(&mut self, all: &[Share]) -> String {
        match all {
            [] => "-".into(),
            [(_, all)] => self.numbers(all),
            all => {
                let shares = all.iter();
                let shares = shares.map(|(of, all)| format!("{of}:{}", self.numbers(all)));
                shares.collect::<Vec<_>>().join(";")
            }
        }
    }
}

/// How many NPCs get a shape, a skin and a paint.
#[derive(Clone, Copy, Default)]
pub struct Count {
    pub shapes: usize,
    pub skins: usize,
    pub paints: usize,
}

pub struct List<'a> {
    pub text: String,
    /// For each rule. Not all of the paints, if the rule has a chance.
    pub counts: Vec<Count>,
    /// From the settings for OBody NG and OSkin NG.
    pub from_others: Count,
    pub looks: Vec<Look<'a>>,
    /// The files that the skins in it need at a new place in the game, and where these are now.
    pub copies: BTreeMap<String, PathBuf>,
}

/// Where a shape or a skin comes from. With an empty list it is what keeps the NPC from having one.
#[derive(Clone, Copy, Default, PartialEq)]
pub enum From {
    #[default]
    Nobody,
    /// Its place in our rules.
    Rule(usize),
    /// Old people get no shape by chance.
    Old,
    /// The settings for OBody NG and OSkin NG.
    Others,
    /// Left to RaceMenu.
    BodyGen,
    /// A mod asks for no skin.
    Keyword,
    Kept(Kept),
}

/// The paints of a rule that somebody can get, and that they surely get one.
pub struct Painted {
    pub rule: usize,
    pub names: Vec<String>,
    pub sure: bool,
}

/// What an adult gets: one of these shapes, and one of these skins. Only one is left for somebody
/// who is there once in the game, if our engine chooses.
pub struct Look<'a> {
    pub npc: &'a Npc,
    /// All records of this person, if there are several.
    pub records: Vec<Id>,
    pub shape: (Vec<usize>, From),
    /// If there are several shapes, the one that somebody with the number of this record gets.
    pub example: Option<usize>,
    pub skin: (Vec<usize>, From),
    pub paints: Vec<Painted>,
    /// Chance decided something of it for this one person, so there is another look for them.
    pub is_rolled: bool,
}

/// Who chooses one of several shapes.
#[derive(Clone, Copy, PartialEq)]
pub enum By {
    Us,
    /// The rest is for OBody NG: those that the game makes many of.
    UsForPeople,
    /// AutoBody AE, which does not know our choice.
    Others,
}

fn is_unique(game: &Game, npc: &Npc) -> bool {
    matches!(*game.sources(npc, Part::Base), [base] if base.unique)
}

/// Call `write::can_read` first, which refuses plugins that cannot be read. What other files say counts
/// where OBody NG and OSkin NG would let it count too. The last one is who chooses the shape, and whether
/// our engine chooses the skin and not OSkin NG.
pub fn make<'a, 'n>(
    game: &'a Game,
    rules: &Rules,
    others: &Others,
    shapes: &'n Shapes,
    skins: &'n [Skin],
    paints: &'n Paints,
    (shapes_by, is_our_skin): (By, bool),
) -> List<'a> {
    let paints: Vec<_> = paints.iter().collect();
    let made_for = paints
        .iter()
        .map(|(name, parts)| sexes_of(name, parts))
        .collect::<Vec<_>>();
    let find = |names: &[String], known: &dyn Fn(&str) -> Option<usize>| -> Vec<usize> {
        names.iter().filter_map(|name| known(name)).collect()
    };
    let same = |a: &str, b: &str| a.eq_ignore_ascii_case(b);
    let shapes_of = |sex: Sex, names: &[String]| {
        let of_sex = &shapes[sex as usize];
        find(names, &|name| of_sex.iter().position(|(n, _)| n == name))
    };
    let skins_of = |names: &[String]| {
        find(names, &|name| {
            skins.iter().position(|skin| same(&skin.name, name))
        })
    };
    let [before, after] = [&others.skins.before, &others.skins.after].map(|rules| {
        let rules = rules.iter().map(|rule| (rule, skins_of(&rule.skins)));
        rules.collect::<Vec<_>>()
    });
    let rows: Vec<_> = rules
        .rules
        .iter()
        .map(|rule| {
            let shapes =
                [Sex::Female, Sex::Male].map(|sex| shapes_of(sex, &rule.shapes[sex as usize]));
            let paint = |name: &str| paints.iter().position(|(n, _)| same(n, name));
            (shapes, skins_of(&rule.skins), find(&rule.paints, &paint))
        })
        .collect();

    let (mut used_shapes, mut used_skins, mut used_paints) = <(Used, Used, Used)>::default();
    let mut looks: HashMap<String, usize> = HashMap::new();
    let mut look_lines = String::new();
    // The last one is for the settings of others.
    let (mut counts, mut all) = (vec![Count::default(); rows.len() + 1], Vec::new());
    let count_of = |from| match from {
        From::Rule(at) => at,
        _ => rows.len(),
    };
    // Thousands of people have the same looks to choose from, so that is only worked out once.
    let (mut splits, mut can_have) = (HashMap::new(), HashMap::new());
    // The lines for each plugin.
    let mut npcs: HashMap<&str, String> = HashMap::new();
    let mut count = 0;
    let own_id = |id| {
        let text = game.text_id(id);
        let id = text.split_once('~').map_or(&*text, |(id, _)| id);
        id[2..].to_owned()
    };
    let number_of = |id| u32::from_str_radix(&own_id(id), 16).expect("it is a number");
    // The engine would roll for each of them.
    let people = game.adults().filter(|npc| is_person(game, npc));
    let records = several_records(game, people);
    for npc in game.adults().filter(|npc| is_person(game, npc)) {
        let Some(home) = game.home(npc.id) else {
            continue;
        };
        let (sex, people) = (sex(game, npc), people_of(game, npc));
        let kept = rules.kept(game, npc);
        let ends = rules.ends(game, npc);
        let fitting = rules.fitting(game, npc);

        // Each of these says what the NPC gets, and from where.
        let shape = sex.and_then(|sex| {
            let ours = |source| {
                let all = fitting.iter().filter(|(_, rule)| rule.source == source);
                let mut all = all.map(|(at, _)| (&rows[*at].0[sex as usize], *at));
                let found = all.find(|(found, _)| !found.is_empty());
                found.map(|(found, at)| (found.clone(), From::Rule(at)))
            };
            let mine = ours(Source::User);
            if ends && mine.is_none() {
                return None;
            }
            let known = |names: &[String]| (shapes_of(sex, names), From::Others);
            let is_there = |(found, _): &(Vec<_>, _)| !found.is_empty();
            let single = others.single(game, npc, sex);
            if single.is_some_and(<[_]>::is_empty) {
                return Some((Vec::new(), From::Others));
            }
            if let Some(found) = single.map(known).filter(is_there) {
                return Some(found);
            }
            if others.bodygen.shapes(game, npc, sex) {
                return Some((Vec::new(), From::BodyGen));
            }
            let group = || others.group(game, npc, sex).map(known).filter(is_there);
            let by_chance = || {
                let found = ours(Source::General)?;
                let is_left_out = !rules.old && is_old(game, npc);
                Some(if is_left_out {
                    (Vec::new(), From::Old)
                } else {
                    found
                })
            };
            let made_for = || ours(Source::MadeFor);
            mine.or_else(group).or_else(made_for).or_else(by_chance)
        });
        let fits = |packs: &[usize]| -> Vec<_> {
            let packs = packs.iter().copied();
            packs.filter(|at| skins[*at].is_for(&people)).collect()
        };
        let wants_none = &others.skins.wants_none;
        let wants_none = wants_none.as_ref().is_some_and(|who| who.fits(game, npc));
        let theirs = |all: &[(&SkinRule, Vec<usize>)]| {
            all.iter().find_map(|(rule, packs)| {
                let found = fits(packs);
                let counts = rule.keeps || !found.is_empty();
                (counts && rule.fits(game, npc, wants_none)).then_some((found, From::Others))
            })
        };
        let ours = |source| {
            let all = fitting.iter().filter(|(_, rule)| rule.source == source);
            let all = all.filter(|(_, rule)| rule.is_for_single() || !wants_none);
            let mut all = all.map(|(at, _)| (fits(&rows[*at].1), From::Rule(*at)));
            all.find(|(found, _)| !found.is_empty())
        };
        let mine = ours(Source::User);
        let skin = if ends && mine.is_none() {
            None
        } else {
            let skin = theirs(&before).or(mine).or_else(|| theirs(&after));
            let skin = skin.or_else(|| ours(Source::MadeFor));
            let skin = skin.or_else(|| ours(Source::General));
            skin.or_else(|| wants_none.then(|| (Vec::new(), From::Keyword)))
        };
        let nothing = || (Vec::new(), kept.map_or(From::Nobody, From::Kept));
        let (shape, from) = shape.unwrap_or_else(nothing);
        let (skin, skin_from) = skin.unwrap_or_else(nothing);
        let shape_name = |at: usize| &*shapes[usize::from(sex == Some(Sex::Male))][at].0;
        let mut split = |from, look: usize, all: Vec<usize>, name: &dyn Fn(usize) -> &'n str| {
            let From::Rule(at) = from else {
                let is_one = !all.is_empty();
                return Rc::new(Vec::from_iter(is_one.then_some((1, all))));
            };
            let known = splits.entry((at, look, sex == Some(Sex::Male), all));
            let shares = |(.., all): &(_, _, _, Vec<_>)| {
                Rc::new(rules.rules[at].splits[look].shares(all, name))
            };
            known.or_insert_with_key(shares).clone()
        };
        // For all others the engine rolls for the one in the world, and that one is not known here.
        // So it is if the game picks who somebody is.
        let person = records.get(&npc.id).map(|all| all[0]);
        let person = person.or_else(|| is_unique(game, npc).then_some(npc.id));
        let person = person.filter(|_| game.picks(npc).is_empty());
        let several = |all: &[Share]| all.iter().map(|(_, all)| all.len()).sum::<usize>() > 1;
        let shape = split(from, 0, shape, &shape_name);
        let skin = split(skin_from, 1, skin, &|at| &skins[at].name);
        // For what others say, OBody NG rolls itself.
        let is_our_shape = match shapes_by {
            By::Us => true,
            By::UsForPeople => from != From::Others,
            By::Others => false,
        };
        let by_chance = [
            is_our_shape && several(&shape),
            is_our_skin && several(&skin),
        ];
        let who = person.map(|id| {
            let all = records.get(&id).map_or(slice::from_ref(&id), |all| all);
            let mut again = all
                .iter()
                .filter_map(|id| rules.again.get(&*game.text_id(*id)));
            let look = |who| match by_chance {
                [true, _] => one_of(&shape, who, "shape", |at| plain(shape_name(at))),
                [_, true] => one_of(&skin, who, "skin", |at| plain(&skins[at].name)),
                _ => None,
            };
            let times = again.next().copied().unwrap_or(0);
            (0..times).fold(number_of(id), |who, _| another(who, look))
        });
        // Only one is left for somebody who is there once, or none.
        let only =
            |all: &[Share], what: &str, ours: bool, name: &dyn Fn(usize) -> &'n str| match who {
                Some(who) if ours => {
                    let name = |at| plain(name(at));
                    Vec::from_iter(one_of(all, who, what, name))
                }
                _ => all.iter().flat_map(|(_, all)| all).copied().collect(),
            };
        let shapes_now = only(&shape, "shape", is_our_shape, &shape_name);
        // The numbers for the types only count with our engine.
        let as_often = [(1, shapes_now.clone())];
        let shares = if shapes_by == By::Us {
            &shape
        } else {
            &as_often[..]
        };
        let example = one_of(shares, number_of(npc.id), "shape", |at| {
            plain(shape_name(at))
        });
        let mut look = Look {
            npc,
            records: records.get(&npc.id).cloned().unwrap_or_default(),
            example: example.filter(|_| shapes_now.len() > 1),
            shape: (shapes_now, from),
            skin: (
                only(&skin, "skin", is_our_skin, &|at| &skins[at].name),
                skin_from,
            ),
            paints: Vec::new(),
            is_rolled: who.is_some() && by_chance.contains(&true),
        };
        counts[count_of(from)].shapes += usize::from(!look.shape.0.is_empty());
        counts[count_of(skin_from)].skins += usize::from(!look.skin.0.is_empty());
        let (mut paint, mut number, mut used) = (String::new(), 0, Vec::new());
        let mut kinds = BTreeSet::new();
        for (at, rule) in fitting {
            let name = |at: usize| paints[at].0.as_str();
            let known = can_have.entry((at, sex.map(|sex| sex == Sex::Male)));
            let (all, of_kinds, numbers) = known.or_insert_with(|| {
                let all = rows[at].2.iter().copied();
                let of_sex = |at: &usize| match sex {
                    Some(sex) => made_for[*at].contains(&sex),
                    None => made_for[*at].len() == 2,
                };
                let all: Vec<_> = all.filter(of_sex).collect();
                let kind = |at: &usize| rules.paint_kinds.get(paints[*at].0).copied();
                let kinds: BTreeSet<_> = all.iter().map(kind).collect();
                (rule.splits[2].shares(&all, name), kinds, None)
            });
            // Whoever may have a tattoo by a choice for them gets none by chance.
            let is_new = kinds.is_disjoint(of_kinds);
            if !of_kinds.is_empty() && (rule.source == Source::User || is_new) {
                kinds.extend(of_kinds.iter().copied());
                counts[at].paints += 1;
                let what = format!("paint{number}");
                let chance = |who| dice(who, &format!("chance of {what}")) % 100;
                let given = only(all, &what, true, &name);
                let gets = who.is_none_or(|who| {
                    let is_new = given.iter().all(|at| !used.contains(at));
                    chance(who) < u32::from(rule.chance) && is_new
                });
                if gets && !given.is_empty() {
                    used.extend(who.map(|_| given[0]));
                    look.paints.push(Painted {
                        rule: at,
                        names: given.iter().map(|at| paints[*at].0.clone()).collect(),
                        sure: who.is_some() || rule.chance == 100,
                    });
                }
                look.is_rolled |= who.is_some() && (rule.chance < 100 || several(all));
                number += 1;
                let color = rule.color.as_ref().map_or("-", |color| &color[1..]);
                let numbers = numbers.get_or_insert_with(|| used_paints.shares(all));
                let _ = writeln!(paint, "paints\t{}\t{color}\t{numbers}", rule.chance);
            }
        }
        all.push(look);
        if rules.heights > 0 && kept.is_none() && !rules.leaves_out(game, npc) {
            let _ = writeln!(paint, "height\t{}", rules.heights);
        }
        // Whoever was chosen for a shape gets exactly this one.
        let is_for_many = |at: usize| rules.rules[at].who.npcs.is_empty();
        let vary = match from {
            From::Rule(at) if !shape.is_empty() && is_for_many(at) => format!("vary\t{VARY}\n"),
            _ => String::new(),
        };
        let number = if shape.is_empty() && skin.is_empty() && paint.is_empty() {
            "-".into()
        } else {
            let of = match sex {
                Some(Sex::Female) => "f",
                Some(Sex::Male) => "m",
                None => "-",
            };
            let shape = used_shapes_of(&mut used_shapes, shapes, sex, &shape);
            let skin = used_skins.shares(&skin);
            let look = format!("look\t{of}\t{shape}\t{skin}\n{vary}{paint}");
            let next = looks.len();
            let number = looks.get(&look).copied().unwrap_or_else(|| {
                look_lines += &look;
                looks.insert(look, next);
                next
            });
            number.to_string()
        };
        let lines = npcs.entry(&home.name).or_default();
        let person = who.map_or(String::new(), |who| format!("\t{who:X}"));
        let _ = writeln!(lines, "npc\t{}\t{number}{person}", own_id(npc.id));
        count += 1;
    }
    let player = rules.player.as_ref().and_then(|name| {
        let sexes = [(Sex::Female, 'f'), (Sex::Male, 'm')].into_iter();
        let mut found = sexes.filter_map(|(sex, of)| {
            let shape = shapes_of(sex, slice::from_ref(name));
            let shape = (!shape.is_empty()).then_some([(1, shape)])?;
            Some((
                of,
                used_shapes_of(&mut used_shapes, shapes, Some(sex), &shape),
            ))
        });
        found.next()
    });
    if player.is_some() {
        // Nobody knows here of which race the player is, so the engine needs all that adults have.
        // shortcut: not a race that no NPC has. Its player keeps the plain body.
        // The engine would roll for each of them.
        let people = game.adults().filter(|npc| is_person(game, npc));
        let races = people.flat_map(|npc| game.sources(npc, Part::Traits));
        let races: BTreeSet<_> = races.filter_map(|npc| npc.race).collect();
        for race in races {
            let Some(home) = game.home(race) else {
                continue;
            };
            let lines = npcs.entry(&home.name).or_default();
            let _ = writeln!(lines, "race\t{}", own_id(race));
            count += 1;
        }
    }

    let mut text = format!("{FIRST_LINE}\n");
    let women = shapes[0].len();
    for at in used_shapes.0 {
        let of_sex = if at < women { (0, at) } else { (1, at - women) };
        let (name, sliders) = &shapes[of_sex.0][of_sex.1];
        let _ = writeln!(text, "shape\t{}", plain(name));
        for Slider {
            name,
            slim,
            heavy,
            by_weight,
        } in sliders
        {
            let kind = if *by_weight { "steady" } else { "slider" };
            let _ = writeln!(text, "{kind}\t{name}\t{slim:.3}\t{heavy:.3}");
        }
    }
    let mut copies = BTreeMap::new();
    for at in used_skins.0 {
        let _ = writeln!(text, "skin\t{}", plain(&skins[at].name));
        for (place, path) in &skins[at].textures {
            let _ = writeln!(text, "texture\t{place}\t{path}");
        }
        copies.extend(skins[at].of_mod.iter().flat_map(|skin| skin.copies.clone()));
    }
    for at in used_paints.0 {
        let (name, parts) = paints[at];
        let _ = writeln!(text, "paint\t{}", plain(name));
        for (area, path) in parts {
            let area = match area {
                Area::Body => "body",
                Area::Hands => "hands",
                Area::Feet => "feet",
                Area::Face => "face",
            };
            let _ = writeln!(text, "part\t{area}\t{path}");
        }
    }
    text += &look_lines;
    if let Some((sex, shape)) = player {
        let _ = writeln!(text, "player\t{sex}\t{shape}");
    }
    // All of them: the engine leaves alone whom a plugin has changed that is not named here.
    for plugin in &game.plugins {
        let _ = writeln!(text, "plugin\t{}", plugin.name);
        text += npcs.get(plugin.name.as_str()).map_or("", String::as_str);
    }
    let _ = writeln!(text, "end\t{count}");
    List {
        text,
        from_others: counts.pop().unwrap_or_default(),
        counts,
        looks: all,
        copies,
    }
}

/// The shapes for men are numbered after those for women.
fn used_shapes_of(used: &mut Used, shapes: &Shapes, sex: Option<Sex>, all: &[Share]) -> String {
    let before = if sex == Some(Sex::Male) {
        shapes[0].len()
    } else {
        0
    };
    let after = |all: &Vec<usize>| all.iter().map(|at| at + before).collect();
    let all: Vec<_> = all.iter().map(|(of, all)| (*of, after(all))).collect();
    used.shares(&all)
}

/// Only for the log of the engine.
fn plain(name: &str) -> Cow<'_, str> {
    // Most are like that, and there can be millions of these.
    if name.bytes().all(|byte| (b' '..=b'~').contains(&byte)) {
        name.into()
    } else {
        name.replace(char::is_control, " ").into()
    }
}

/// Names in the rules that no pack for our engine has.
pub fn unknown_paints(rules: &Rules, paints: &Paints) -> Vec<String> {
    let names: Vec<_> = paints.keys().cloned().collect();
    let mut lines = Vec::new();
    for rule in &rules.rules {
        for name in rule.paints.iter().filter(|name| !lists(&names, name)) {
            lines.push(no_such(&rule.name, "tattoo", name));
        }
    }
    lines
}

pub fn save(text: &str, output: &Path) -> io::Result<()> {
    let file = output.join(LIST);
    fs::create_dir_all(file.parent().expect("it is in a folder"))?;
    let half = file.with_extension("new");
    fs::write(&half, text)?;
    fs::rename(half, file)
}
