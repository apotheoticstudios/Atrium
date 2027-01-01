//! Clothes without files for BodySlide, made for a body that is installed. Whoever makes such files
//! lets the cloth go with the nearest skin of the body, and this does the same. For whom clothes were
//! made is no guess: the skin that they bring along lies exactly on that body.
use crate::blocks::{Nif, Shape};
use crate::bodies;
use crate::mesh::{Moves, Point};
use crate::plan::{Build, Left, Plan, common, is_body, sex};
use crate::project::{Fit, Preset, Project, Set, in_parallel, mix, text};
use crate::shape::{Change, Place, places};
use crate::size::{Kind, Sliders, Values, presets};
use crate::through::{Grid, dot, less, ways};
use crate::{game, make, nif, parts};
use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::UNIX_EPOCH;
use std::{fs, io};

/// To look at thousands of meshes takes a while, so this is kept.
const FILE: &str = "Atrium clothes.txt";
/// With another number, all of them are looked at and built again.
const HEAD: &str =
    "Atrium clothes 5. What the clothes without files for BodySlide are. Can be deleted.";

/// This near is the same skin, in units of 1.43 cm.
const SAME: f32 = 0.06;
/// Two shapes of the body that are this near are the same one.
const EQUAL: f32 = 0.01;
/// How much of the skin has to lie on the body, and how many of its points at least. Skin for another
/// body crosses it here and there, and a small part of an arm looks the same in many shapes.
const SHARE: f32 = 0.75;
const LEAST: usize = 200;
/// So many points of a mesh are enough to find the shapes that are near.
const FEW: usize = 200;
/// So many points of the body move each one of the cloth.
const PULL: usize = 16;
/// Cloth that is further away than this from the body goes along less and less, until it stays.
const FAR: [f32; 2] = [12., 32.];
/// So many presets of the mod with the body are tried.
const PRESETS: usize = 16;

/// The sliders with which a body looks like another one, slim and heavy. Clothes for that one lie this
/// near to it on average, and this much nearer than to the body without sliders. Arms look the same in
/// many.
const KNOWN: &str = include_str!("known.txt");
const LIKE: f32 = 0.4;
const NEARER: f32 = 0.15;
const ALIKE: f32 = 0.05;
/// The skin in clothes is not further away from the shape that is like theirs, and this far from where
/// it ends, the shape does not follow it any more.
const ASIDE: f32 = 1.5;
const FADES: f32 = 4.;

/// The bones of an arm and its hand have one of these in their names.
const ARM: [&str; 4] = ["upperarm", "forearm", "hand", "finger"];

/// Skin that took the place of another one can be this much above cloth that was over the other.
const ABOVE: f32 = 0.25;

/// What a mesh is.
#[derive(Clone, Copy, Debug, PartialEq)]
enum What {
    /// Not worn, or for nobody here.
    Other,
    /// It does not follow the body.
    Stiff,
    /// Made for the body of this build, and the shape of the body in each of its two files.
    Fits(usize, [usize; 2]),
}

/// Adds the clothes that follow a body to its build. Says which of the others cover a body, so they
/// keep their shape. `folder` is the one for the output.
pub fn add(
    project: &Project,
    plan: &mut Plan,
    leave: &[String],
    folder: &Path,
) -> io::Result<Vec<String>> {
    let known: HashSet<_> = project.sets.iter().map(Set::key).collect();
    let mut all = project.worn()?;
    all.retain(|mesh| !known.contains(&mesh.to_lowercase()));
    let bodies: Vec<_> = plan.builds.iter().map(|b| Wearer::of(project, b)).collect();
    // Women and men, and what else decides about a mesh beside its files.
    let mut print = 0;
    for (build, body) in plan.builds.iter().zip(&bodies) {
        let body = body.as_ref().map_or(0, |body| body.print);
        print = mix(print, &[build.body.name, &body.to_string()]);
    }
    let file = folder.join(FILE);
    let mut before = read(&text(&file).unwrap_or_default(), print);
    before.retain(|_, (_, _, what)| !matches!(what, What::Fits(at, _) if *at >= bodies.len()));
    // Those for another body go along with the one of this build, or nothing can be done for them.
    for (build, body) in plan.builds.iter_mut().zip(&bodies) {
        for set in &mut build.sets {
            if let (Some(via), Some(body)) = (&mut set.via, body) {
                via.fit = Some(body.fit(Default::default(), [0; 2]));
                set.print = mix(set.print, &[&body.print.to_string()]);
            }
        }
        let is_lost = |set: &mut Set| {
            set.via.as_ref().is_some_and(|via| {
                let part = || parts::part(&set.output, &set.name);
                via.fit.is_none() || via.sliders.is_empty() && matches!(part(), None | Some("body"))
            })
        };
        for set in build.sets.extract_if(.., is_lost) {
            plan.choices.retain(|choice| choice.mesh != set.output);
            plan.without.push((set.output, vec![set.name]));
        }
    }
    let own_bodies = with_own_body(project, &all);
    let loaded: Vec<_> = bodies
        .iter()
        .map(|body| LazyLock::new(|| body.as_ref().and_then(|body| body.load(project))))
        .collect();
    let found = in_parallel(&all, |mesh| {
        let files = Files::of(project, mesh);
        let owner = project.owner_of_mesh(mesh);
        let may_fit = files.of_game || !owner.is_some_and(|own| own_bodies.contains(&own.place));
        let print = files.paths.each_ref().map(|file| about(file.as_deref()));
        let about = u64::from(may_fit) + 2 * u64::from(files.instead_of.is_some());
        let print = mix(about, &print.each_ref().map(|own| &**own));
        let old = before.get(mesh).filter(|(old, ..)| *old == print);
        let (own, what) = old.map_or_else(
            || match look(plan, &loaded, may_fit, mesh, &files) {
                what @ What::Fits(..) => (content(files.bytes()), what),
                what => (0, what),
            },
            |(_, own, what)| (*own, *what),
        );
        (print, own, what, files.paths)
    });
    let mut lines = format!("{HEAD}\n{print:016x}\n");
    let mut stiff = Vec::new();
    for (mesh, (print, own, what, files)) in all.into_iter().zip(found) {
        let what_is_it = match what {
            What::Other => "other".to_owned(),
            What::Stiff => "stiff".to_owned(),
            What::Fits(at, [slim, heavy]) => format!("{at}/{slim}/{heavy}"),
        };
        lines += &format!("{print:016x} {own:016x} {what_is_it} {mesh}\n");
        match what {
            What::Other => (),
            What::Stiff => stiff.push(mesh),
            What::Fits(at, worn) => {
                let ([Some(slim), Some(heavy)], Some(body)) = (files, &bodies[at]) else {
                    continue;
                };
                let fit = body.fit([slim, heavy], worn);
                let set = Set::fitted(project, &mesh, fit, own);
                if let Some(mesh) = leave.iter().find(|own| own.to_lowercase() == set.key()) {
                    let own = project.owner(&set.path).map(|own| own.name.clone());
                    plan.left.push(Left {
                        mesh: mesh.clone(),
                        sets: vec![(set.name, own)],
                        bare: false,
                    });
                } else {
                    plan.builds[at].sets.push(set);
                }
            }
        }
    }
    // Before the first build there is no such folder, and it is no fault if this cannot be written.
    if folder.is_dir() && text(&file).is_ok_and(|old| old != lines) {
        let new = folder.join(format!("{FILE}.new"));
        let _ = fs::write(&new, lines).and_then(|()| fs::rename(&new, &file));
    }
    Ok(stiff)
}

/// What was found out the last time, if the bodies are still the same. It has the print of the files
/// by their times, and by what is in them.
fn read(text: &str, print: u64) -> HashMap<String, (u64, u64, What)> {
    let mut lines = text.lines();
    let number = |own: &str| u64::from_str_radix(own, 16).ok();
    if lines.next() != Some(HEAD) || lines.next().and_then(number) != Some(print) {
        return HashMap::new();
    }
    let line = |line: &str| {
        let (print, rest) = line.split_once(' ')?;
        let (own, rest) = rest.split_once(' ')?;
        let (what, mesh) = rest.split_once(' ')?;
        let what = match what {
            "other" => What::Other,
            "stiff" => What::Stiff,
            _ => {
                let all: Result<Vec<_>, _> = what.split('/').map(str::parse).collect();
                let [at, slim, heavy] = all.ok()?[..] else {
                    return None;
                };
                What::Fits(at, [slim, heavy])
            }
        };
        Some((mesh.to_owned(), (number(print)?, number(own)?, what)))
    };
    lines.filter_map(line).collect()
}

/// The mods that bring somebody with a body of their own. Their clothes are for that one.
fn with_own_body(project: &Project, all: &[String]) -> HashSet<usize> {
    let bodies = all.iter().filter(|mesh| {
        let mesh = mesh.to_lowercase();
        let file = mesh.rsplit('\\').next().unwrap_or_default();
        file.contains("malebody") && !mesh.contains("\\character assets\\")
    });
    let owners = bodies.filter_map(|mesh| project.owner_of_mesh(mesh));
    owners.map(|own| own.place).collect()
}

/// Size and time of a file. Empty if it is not there.
fn about(file: Option<&Path>) -> String {
    let about = file.and_then(|file| fs::metadata(file).ok());
    let text = about.and_then(|about| {
        let time = about.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
        Some(format!("{}|{}", about.len(), time.as_nanos()))
    });
    text.unwrap_or_default()
}

/// The files of finished clothes, for somebody slim and somebody heavy.
struct Files {
    /// Twice the archive if they are in one.
    paths: [Option<PathBuf>; 2],
    /// What they are called in there.
    packed: Option<String>,
    /// They were made for the body of the game.
    of_game: bool,
    /// Where the game has its own.
    instead_of: Option<PathBuf>,
    bytes: OnceCell<[Option<Vec<u8>>; 2]>,
}

impl Files {
    fn of(project: &Project, mesh: &str) -> Self {
        let archive = project.packed.get(mesh);
        Self {
            paths: match archive {
                Some(archive) => [Some(archive.clone()), Some(archive.clone())],
                None => ["_0.nif", "_1.nif"].map(|end| project.of_mod(&format!("{mesh}{end}"))),
            },
            packed: archive.map(|_| mesh.to_owned()),
            of_game: archive.is_some_and(|archive| game::is_own(archive)),
            instead_of: project.of_game.get(&mesh.to_lowercase()).cloned(),
            bytes: OnceCell::new(),
        }
    }

    fn bytes(&self) -> &[Option<Vec<u8>>; 2] {
        self.bytes
            .get_or_init(|| match (&self.paths, &self.packed) {
                ([Some(archive), _], Some(mesh)) => game::unpack(archive, mesh),
                _ => self.paths.each_ref().map(|file| read_at(file.as_deref())),
            })
    }

    /// Whether these only mend what the game has, as the unofficial patch does.
    fn are_as_in_game(&self, mesh: &str, own: [&Mesh; 2]) -> bool {
        let Some(archive) = &self.instead_of else {
            return false;
        };
        let game = game::unpack(archive, &mesh.to_lowercase());
        let mut both = own.into_iter().zip(game);
        both.all(|(own, game)| {
            game.and_then(Mesh::of)
                .is_some_and(|game| own.lies_as(&game))
        })
    }

    /// The start of a file is enough for these, unless it is in an archive.
    fn names(&self) -> Option<BTreeSet<Vec<u8>>> {
        if self.packed.is_none() {
            return nif::names(self.paths[1].as_deref()?);
        }
        let head = nif::head_in(self.bytes()[1].as_deref()?)?;
        Some(head.names.into_iter().collect())
    }
}

fn read_at(file: Option<&Path>) -> Option<Vec<u8>> {
    fs::read(file?).ok()
}

/// What is in these files, as a number. The same file has another time in Data than in its mod, and
/// one that was built must not look new after that.
fn content(files: &[Option<Vec<u8>>]) -> u64 {
    files.iter().fold(0, |all, file| {
        let file = file.as_deref().unwrap_or_default();
        file.chunks(8).fold(all ^ file.len() as u64, |all, part| {
            let mut own = [0; 8];
            own[..part.len()].copy_from_slice(part);
            let mixed = (all ^ u64::from_le_bytes(own)).wrapping_mul(0x0100_0000_01b3);
            mixed.rotate_left(23)
        })
    })
}

fn look(
    plan: &Plan,
    bodies: &[impl std::ops::Deref<Target = Option<Arc<Body>>>],
    may_fit: bool,
    mesh: &str,
    files: &Files,
) -> What {
    let names = files.names().unwrap_or_default();
    // Nothing else can be on the skin of a body.
    let has = |bone: &[u8]| names.iter().any(|name| name.starts_with(bone));
    let is_body = has(b"NPC Pelvis");
    let is_near = is_body || has(b"NPC L Calf") || has(b"NPC L Forearm");
    if !is_near || names.contains(&b"BODYTRI"[..]) {
        return What::Other;
    }
    let names: Vec<_> = names.iter().map(|n| String::from_utf8_lossy(n)).collect();
    let names = names.join(" ");
    // In small letters, or the bone "SkirtFBone01" would say that it is for women.
    let sex = sex(&format!("{mesh} {}", names.to_lowercase()));
    // UBE only wears what is in its own folder.
    let others = plan
        .builds
        .iter()
        .filter(|b| !b.body.name.starts_with("UBE"));
    let is_for = |build: &&Build| sex.is_none_or(|sex| build.body.sex == sex);
    if bodies::is_for_children(&format!("{mesh} {names}")) || others.filter(is_for).count() == 0 {
        return What::Other;
    }
    // Whoever installed nothing for the clothes of the game gets one note, and no list of them all.
    let stiff = if is_body && !files.of_game {
        What::Stiff
    } else {
        What::Other
    };
    let fits = || {
        let [slim, heavy] = files.bytes().each_ref().map(|own| Mesh::of(own.clone()?));
        let (slim, heavy) = (slim?, heavy?);
        if !slim.is_like(&heavy) || !make::can(&heavy.file) {
            return None;
        }
        let is_for = |at: usize| sex.is_none_or(|sex| plan.builds[at].body.sex == sex);
        let all = || bodies.iter().enumerate().filter(|(at, _)| is_for(*at));
        let game = |body: &Body| body.game.filter(|_| sex.is_some());
        let game = all().find_map(|(at, body)| Some(What::Fits(at, game(body.as_deref()?)?)));
        let of = |body: &Body| Some([body.worn_in(&slim, 0)?, body.worn_in(&heavy, 1)?]);
        let seen = || all().find_map(|(at, body)| Some(What::Fits(at, of(body.as_deref()?)?)));
        // These are all for the body of the game, also armour that shows no skin. But with one file for
        // both, one of them does not have the shape that it should have.
        let sure = game.filter(|_| files.of_game && slim.file != heavy.file);
        let is_game = || files.of_game || files.are_as_in_game(mesh, [&slim, &heavy]);
        sure.or_else(seen).or_else(|| game.filter(|_| is_game()))
    };
    may_fit.then(fits).flatten().unwrap_or(stiff)
}

/// A finished mesh of a mod.
pub struct Mesh {
    pub file: Vec<u8>,
    pub places: Vec<Place>,
}

impl Mesh {
    fn read(file: &Path) -> Option<Self> {
        Self::of(fs::read(file).ok()?)
    }

    pub fn of(file: Vec<u8>) -> Option<Self> {
        let places = places(&file)?;
        Some(Self { file, places })
    }

    /// Whether the game can go from one to the other, and there is cloth. Skin alone is somebody's
    /// body.
    fn is_like(&self, other: &Self) -> bool {
        let names: HashSet<_> = self.places.iter().map(|place| &place.name).collect();
        let same =
            |(own, other): (&Place, &Place)| own.name == other.name && own.count() == other.count();
        names.len() == self.places.len()
            && self.places.len() == other.places.len()
            && self.places.iter().zip(&other.places).all(same)
            && self.places.iter().any(|place| place.skin == Some(false))
    }

    /// Whether nearly all of it is where the other one has something. Whoever makes clothes for
    /// another body moves far more.
    fn lies_as(&self, other: &Self) -> bool {
        let all = |mesh: &Self| -> Vec<Point> {
            let places = mesh.places.iter();
            places.flat_map(|place| mesh.worn(place)).collect()
        };
        let (own, other) = (all(self), all(other));
        let ways = vec![[0.; 3]; other.len()];
        let Some(other) = Near::of(other, ways) else {
            return false;
        };
        let own: Vec<_> = own.iter().step_by(own.len() / (10 * FEW) + 1).collect();
        let same = own
            .iter()
            .filter(|at| !other.nearest(***at, 1, 0.1).is_empty());
        same.count() * 20 >= own.len() * 19
    }

    /// The points of a shape, as somebody wears it.
    pub fn worn(&self, place: &Place) -> Vec<Point> {
        let points = place.points(&self.file);
        points.into_iter().map(|at| place.on_body(at)).collect()
    }

    /// All skin that can be seen. `None` without any.
    fn skin(&self) -> Option<Grid> {
        let skin = self.places.iter().filter(|place| place.skin == Some(true));
        let all = skin.flat_map(|place| {
            let points = self.worn(place);
            let all = place.triangles(&self.file).into_iter();
            all.map(move |corners| corners.map(|at| points[at]))
        });
        Grid::new(all.collect::<Vec<_>>().into_iter())
    }
}

/// What the sliders have to be for the bodies in `known.txt`, and whether it is that of the game. Only
/// those for which a body has all.
fn known(has: impl Fn(&str) -> bool) -> Vec<(bool, [HashMap<String, Values>; 2])> {
    let values = |one: &str| {
        let all = one.split(',').map(|own| {
            let (name, much) = own.trim().rsplit_once(' ')?;
            has(name).then_some((name.to_owned(), [Some(much.parse().ok()?); 2]))
        });
        all.collect::<Option<HashMap<_, _>>>()
    };
    let lines = KNOWN.lines().filter(|line| !line.starts_with('#'));
    let all = lines.filter_map(|line| {
        let (name, both) = line.split_once(':')?;
        let (slim, heavy) = both.split_once(';')?;
        Some((name == "The game", [values(slim)?, values(heavy)?]))
    });
    all.collect()
}

/// The body of a build, and what its mod knows about its shapes. Not loaded yet.
struct Wearer {
    set: Arc<Set>,
    presets: Arc<Vec<Preset>>,
    print: u64,
}

impl Wearer {
    /// `None` if nothing can be fitted to it.
    fn of(project: &Project, build: &Build) -> Option<Self> {
        let set = build.sets.iter().find(|set| is_body(set));
        let set = set.filter(|_| project.knows_meshes && !build.extended)?;
        let owner = |file: &Path| project.owner(file).map(|own| own.place);
        // Clothes are made in the shapes that the mod with the body has.
        let own = project.presets.iter().filter(|preset| {
            build.presets.iter().any(|(name, _)| *name == preset.name)
                && owner(&preset.file) == owner(&set.path)
        });
        let presets: Vec<_> = own.take(PRESETS).cloned().collect();
        let mut print = mix(set.print, &[HEAD]);
        for preset in &presets {
            print = mix(print, &[&preset.name, &preset.print.to_string()]);
        }
        let meshes = set.meshes();
        let finished = meshes
            .iter()
            .map(|own| read_at(project.of_mod(own).as_deref()));
        let finished: Vec<_> = finished.collect();
        print = mix(print, &[&content(&finished).to_string()]);
        Some(Self {
            set: Arc::new(set.clone()),
            presets: Arc::new(presets),
            print,
        })
    }

    fn load(&self, project: &Project) -> Option<Arc<Body>> {
        body(project, &self.set, &self.presets, self.print)
    }

    fn fit(&self, meshes: [PathBuf; 2], worn: [usize; 2]) -> Fit {
        Fit {
            meshes,
            worn,
            body: self.set.clone(),
            presets: self.presets.clone(),
            print: self.print,
            skin: None,
            ready: None,
        }
    }
}

/// A body takes as long to read as many outfits, and each of them needs it.
pub fn body(project: &Project, set: &Set, presets: &[Preset], print: u64) -> Option<Arc<Body>> {
    static LOADED: Mutex<BTreeMap<u64, Option<Arc<Body>>>> = Mutex::new(BTreeMap::new());
    let mut loaded = LOADED.lock().ok()?;
    let own = loaded.entry(print);
    own.or_insert_with(|| Body::read(project, set, presets).map(Arc::new))
        .clone()
}

pub struct Body {
    /// As its files have it, before any slider moves it.
    bare: Vec<Point>,
    sliders: Sliders,
    /// The shapes that its mod has.
    pub worn: Vec<Near>,
    /// Which of them the finished mesh of its mod has, for a slim and for a heavy body, and which one
    /// is `bare`.
    own: [Option<usize>; 3],
    /// Those of other bodies, each slim and then heavy.
    known: Range<usize>,
    /// The two of the game among these.
    game: Option<[usize; 2]>,
    /// The one that other bodies have too.
    pub common: Option<Common>,
    /// How much each point belongs to an arm.
    arms: Option<Vec<f32>>,
}

/// The shape that a body has in common with others, as a mesh to take its skin from.
pub struct Common {
    pub mesh: Nif,
    pub skin: Shape,
    /// This one, and the one without any sliders.
    pub shapes: [Form; 2],
}

pub struct Form {
    /// Which of the shapes of the body it is.
    pub at: usize,
    pub surface: Grid,
}

impl Body {
    fn read(project: &Project, set: &Set, presets_of: &[Preset]) -> Option<Self> {
        let mesh = Mesh::read(&project.shapes(set)?)?;
        let skin = mesh.places.iter().filter(|place| place.skin == Some(true));
        let place = skin.max_by_key(|place| place.count())?;
        let change = Change::of(project, set).ok()?;
        let (bare, triangles) = (place.points(&mesh.file), place.triangles(&mesh.file));
        // The one that is finished can have another shape than all the others.
        let finished = set.meshes().into_iter().map(|mesh| {
            let mesh = Mesh::read(&project.of_mod(&mesh)?)?;
            let mut same = mesh
                .places
                .iter()
                .filter(|own| own.count() == place.count());
            same.next().map(|own| mesh.worn(own))
        });
        let mut all: Vec<_> = finished.collect();
        all.resize(2, None);
        all.push(Some(mesh.worn(place)));
        let mut values = vec![HashMap::new()];
        for preset in presets_of {
            let mut own = presets(&preset.file).ok()?;
            values.extend(own.remove(&preset.name));
        }
        let shaped = |heavy, values: &HashMap<String, Values>| {
            let mut points = bare.clone();
            change.apply(&place.name, heavy, values, &mut points);
            let points = points.into_iter().map(|at| place.on_body(at));
            points.collect::<Vec<_>>()
        };
        for values in &values {
            all.extend([0, 1].map(|heavy| Some(shaped(heavy, values))));
        }
        let arms = Nif::read(&mesh.file).and_then(|nif| arms(&nif, &place.name));
        let arms = arms.filter(|arms| arms.len() == bare.len());
        let (mut worn, mut own) = (Vec::<Near>::new(), [None; 3]);
        for (at, points) in all.into_iter().enumerate() {
            let Some(points) = points else {
                continue;
            };
            let known = worn.iter().position(|own| {
                let mut all = own.points.iter().flatten().zip(points.iter().flatten());
                all.all(|(a, b)| (a - b).abs() < EQUAL)
            });
            if let Some(own) = own.get_mut(at) {
                *own = known.or(Some(worn.len()));
            }
            if known.is_none() {
                worn.push(Near::new(points, &triangles)?);
            }
        }
        let sliders = change.sliders(&place.name);
        let first = worn.len();
        let mut game = None;
        for (is_game, both) in known(|name| sliders.iter().any(|own| own.0 == name)) {
            if is_game {
                game = Some([worn.len(), worn.len() + 1]);
            }
            for (heavy, values) in both.iter().enumerate() {
                worn.push(Near::new(shaped(heavy, values), &triangles)?);
            }
        }
        let known = first..worn.len();
        let way = common(|name| sliders.iter().any(|own| own.0 == name));
        let common = way.and_then(|(_, way)| {
            let values = way.iter().map(|name| ((*name).into(), [Some(100.); 2]));
            let mut points = bare.clone();
            change.apply(&place.name, 1, &values.collect(), &mut points);
            let points = points.into_iter().map(|at| place.on_body(at)).collect();
            let mesh = Nif::read(&mesh.file)?;
            let mut shapes = mesh.shapes()?.into_iter();
            let skin = shapes.find(|own| own.name == place.name.as_bytes())?;
            worn.push(Near::new(points, &triangles)?);
            let form = |at: usize| {
                let all = triangles.iter();
                let all = all.map(|corners| corners.map(|own| worn[at].points[own]));
                let surface = Grid::new(all)?;
                Some(Form { at, surface })
            };
            let shapes = [form(worn.len() - 1)?, form(own[2]?)?];
            Some(Common { mesh, skin, shapes })
        });
        let sliders = sliders
            .iter()
            .filter(|(_, slider)| slider.kind == Kind::Shape);
        let zero = place.on_body([0.; 3]);
        let sliders = sliders.map(|(name, slider)| {
            let turned = |far: Point| less(place.on_body(far), zero);
            let moves = slider.moves.iter().map(|(at, far)| (*at, turned(*far)));
            (name.clone(), slider.with(moves.collect()))
        });
        Some(Self {
            bare: mesh.worn(place),
            sliders: sliders.collect(),
            worn,
            own,
            known,
            game,
            common,
            arms,
        })
    }

    /// Which of its shapes the body has in this mesh. `None` if it was made for another one, or if
    /// too little of the skin can be seen.
    fn worn_in(&self, mesh: &Mesh, heavy: usize) -> Option<usize> {
        let skin = mesh.places.iter().filter(|place| place.skin == Some(true));
        let skin: Vec<_> = skin.flat_map(|place| mesh.worn(place)).collect();
        // How far away it is on average, for how many points, and how much of it is the same.
        let far = |body: &Near, count: usize| {
            let (mut near, mut same, mut sum) = (0, 0, 0.);
            for point in skin.iter().step_by(skin.len() / count + 1) {
                // Hands and the head are no part of the body.
                let Some((at, _)) = body.nearest(*point, 1, 2.).pop() else {
                    continue;
                };
                near += 1;
                let far = dot(less(*point, body.points[at]), body.ways[at]).abs();
                same += usize::from(far < SAME);
                sum += far;
            }
            let all = near.max(1) as f32;
            (sum / all, near, same as f32 / all)
        };
        // A few points say which ones are worth a closer look.
        let first = self.worn.iter().map(|body| far(body, FEW).0);
        let mut first: Vec<_> = first.zip(0..).collect();
        first.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut all = vec![None; self.worn.len()];
        for at in first.iter().take(4).map(|own| own.1).chain(self.own[heavy]) {
            let (far, near, same) = far(&self.worn[at], 10 * FEW);
            all[at] = (near >= LEAST && same >= SHARE).then_some(far);
        }
        let Some(best) = all.iter().flatten().copied().min_by(f32::total_cmp) else {
            let bare = far(&self.worn[self.own[2]?], 10 * FEW).0;
            // Some mods have the same mesh for somebody slim and somebody heavy.
            let known = first.iter().filter(|own| self.known.contains(&own.1));
            let known = known.take(4).filter_map(|(_, at)| {
                let (far, near, _) = far(&self.worn[*at], 10 * FEW);
                (near >= LEAST && far < LIKE && far + NEARER < bare).then_some((*at, far))
            });
            // Most clothes are for the body of the game.
            let first = |own: &(usize, f32)| {
                let is_game = self.game.is_some_and(|game| game.contains(&own.0));
                own.1 - if is_game { ALIKE } else { 0. }
            };
            return Some(known.min_by(|a, b| first(a).total_cmp(&first(b)))?.0);
        };
        // If only the arms can be seen, several are the same. Most clothes have the finished shape.
        let is_best = |at: &usize| all[*at].is_some_and(|far| far < best + EQUAL);
        let own = self.own[heavy].into_iter().chain(0..all.len());
        own.into_iter().find(is_best)
    }
}

/// What the sliders of the body do with these clothes.
pub fn change<'a>(project: &Project, set: &'a Set, fit: &Fit) -> io::Result<Change<'a>> {
    let read = || {
        let body = body(project, &fit.body, &fit.presets, fit.print)?;
        let [slim, heavy] = match &fit.ready {
            Some(ready) => ready.each_ref().map(|own| Mesh::of(own.clone())),
            None => fit.meshes.each_ref().map(|file| Mesh::read(file)),
        };
        let (slim, heavy) = (slim?, heavy?);
        slim.is_like(&heavy).then_some((body, [slim, heavy]))
    };
    let (body, meshes) = read().ok_or_else(|| io::Error::other("Its files have changed."))?;
    // The skin in the clothes says better than the sliders how the other body looks.
    let worn = |heavy: usize| {
        let (at, mesh): (_, &Mesh) = (fit.worn[heavy], &meshes[heavy]);
        let worn = body.worn.get(at)?;
        let skin = body.known.contains(&at).then(|| mesh.skin()).flatten();
        Some(skin.map_or_else(|| worn.clone(), |skin| worn.onto(&skin)))
    };
    let (Some(slim), Some(heavy)) = (worn(0), worn(1)) else {
        return Err(io::Error::other("This shape of the body is not known."));
    };
    // Beside the hip there is a hand, which does not go along with it.
    let parts = body.arms.as_ref().map(|arms| {
        let others = heavy.only(|at| arms[at] < 0.9);
        [others, heavy.only(|at| arms[at] > 0.1)]
    });
    let nif = Nif::read(&meshes[1].file);
    let (mut shapes, mut starts, mut made) = (HashMap::new(), HashMap::new(), HashMap::new());
    let mut names = BTreeMap::new();
    for (at, place) in meshes[1].places.iter().enumerate() {
        // The same points of the body move it back and then to the new shape. So nothing changes for
        // somebody who has the shape that it was made in.
        let worn = meshes[1].worn(place);
        let arms = nif.as_ref().and_then(|nif| arms(nif, &place.name));
        let pull = |(at, point): (usize, &Point)| {
            let arm = arms.as_ref().and_then(|arms| arms.get(at));
            let Some((arm, [others, arms])) = arm.zip(parts.as_ref()) else {
                return heavy.pull(*point);
            };
            if let Some(same) = heavy.same(*point) {
                return vec![(same, 1.)];
            }
            let each = [(others, 1. - arm), (arms, *arm)].into_iter();
            let each = each
                .filter(|(_, part)| *part > 0.)
                .flat_map(|(near, part)| {
                    let all = near.pull(*point).into_iter();
                    all.map(move |(at, share)| (at, share * part))
                });
            each.collect()
        };
        let pulls: Vec<_> = worn.iter().enumerate().map(pull).collect();
        let start = [0, 1].map(|at_heavy| {
            let (mesh, worn) = (&meshes[at_heavy], [&slim, &heavy][at_heavy]);
            let own = &mesh.places[at];
            let mut points = own.points(&mesh.file);
            for (point, pull) in points.iter_mut().zip(&pulls) {
                let mut far = [0.; 3];
                for (at, share) in pull {
                    let way = less(body.bare[*at], worn.points[*at]);
                    (0..3).for_each(|i| far[i] += way[i] * share);
                }
                let far = own.in_file(far);
                (0..3).for_each(|i| point[i] += far[i]);
            }
            points
        });
        // Which points of the cloth each one of the body moves. Most sliders only move a few.
        let mut moved = vec![Vec::new(); body.bare.len()];
        for (at, pull) in pulls.iter().enumerate() {
            pull.iter()
                .for_each(|(own, share)| moved[*own].push((at, *share)));
        }
        let sliders = body.sliders.iter().map(|(name, slider)| {
            let mut all = vec![[0_f32; 3]; pulls.len()];
            for (own, way) in slider.moves.iter() {
                for (at, share) in moved.get(usize::from(*own)).into_iter().flatten() {
                    (0..3).for_each(|i| all[*at][i] += way[i] * share);
                }
            }
            // Less than this is nothing in the file for the morphs either.
            let moves = (0..).zip(all);
            let moves = moves.filter(|(_, far)| far.iter().any(|own| own.abs() >= 0.0001));
            let moves: Moves = moves.map(|(at, far)| (at, place.in_file(far))).collect();
            (name.clone(), slider.with(moves))
        });
        shapes.insert(place.name.clone(), sliders.collect());
        starts.insert(place.name.clone(), start);
        let as_made = meshes.each_ref().map(|own| {
            let place = &own.places[at];
            let mut points = place.points(&own.file);
            if fit.skin.as_ref() == Some(&place.name) {
                let ways = ways(&points, &place.triangles(&own.file));
                for (point, (way, _)) in points.iter_mut().zip(ways) {
                    (0..3).for_each(|i| point[i] -= way[i] * ABOVE);
                }
            }
            points
        });
        made.insert(place.name.clone(), as_made);
        names.insert(place.name.clone(), place.name.clone());
    }
    Ok(Change {
        set,
        shapes,
        names,
        starts,
        made,
    })
}

/// How much of what moves each point of a shape is an arm with its hand, from 0 to 1. `None` if the
/// mesh does not say it.
fn arms(nif: &Nif, shape: &str) -> Option<Vec<f32>> {
    let mut all = nif.shapes()?.into_iter();
    let shape = all.find(|own| own.name == shape.as_bytes())?;
    let bones = nif.bones(&shape)?.into_iter().map(|name| {
        let name = String::from_utf8_lossy(name).to_lowercase();
        ARM.iter().any(|own| name.contains(own))
    });
    let bones: Vec<_> = bones.collect();
    let of = |pulls: Vec<(usize, f32)>| {
        let sum = |all: &mut dyn Iterator<Item = &(usize, f32)>| all.map(|own| own.1).sum::<f32>();
        let arm = sum(&mut pulls.iter().filter(|own| bones.get(own.0) == Some(&true)));
        let all = sum(&mut pulls.iter());
        if all > 0. { arm / all } else { 0. }
    };
    Some(nif.pulls(&shape)?.into_iter().map(of).collect())
}

/// The points of a body, where its skin looks at each, and which of them are in each cell, in the
/// order of the cells.
#[derive(Clone)]
pub struct Near {
    pub points: Vec<Point>,
    pub ways: Vec<Point>,
    cells: Vec<(u32, u32)>,
}

impl Near {
    /// `None` for a damaged mesh.
    pub fn new(points: Vec<Point>, triangles: &[[usize; 3]]) -> Option<Self> {
        let ways = ways(&points, triangles).into_iter().map(|(way, _)| way);
        let ways = ways.collect();
        Self::of(points, ways)
    }

    fn of(points: Vec<Point>, ways: Vec<Point>) -> Option<Self> {
        let cell = |point: &Point| Some(Grid::around(&[*point])?.next()?.0);
        let cells: Option<Vec<_>> = points.iter().map(cell).collect();
        let mut cells: Vec<_> = cells?.into_iter().zip(0..).collect();
        cells.sort_unstable();
        Some(Self {
            ways,
            points,
            cells,
        })
    }

    /// The nearest points, and how far away they are. None that are further away than this.
    pub fn nearest(&self, to: Point, count: usize, most: f32) -> Vec<(usize, f32)> {
        let mut far = 1_f32.min(most);
        loop {
            let ends = [-far, far].map(|far| to.map(|at| at + far));
            let rows = Grid::around(&ends).into_iter().flatten();
            let near = rows.flat_map(|(first, last)| {
                let start = self.cells.partition_point(|(cell, _)| *cell < first);
                let row = self.cells[start..].iter();
                row.take_while(move |(cell, _)| *cell <= last)
            });
            let near = near.map(|(_, at)| {
                let way = less(self.points[*at as usize], to);
                (*at as usize, dot(way, way).sqrt())
            });
            let mut near: Vec<_> = near.filter(|(_, own)| *own <= far).collect();
            if near.len() >= count || far >= most {
                let order = |a: &(usize, f32), b: &(usize, f32)| a.1.total_cmp(&b.1);
                if near.len() > count {
                    near.select_nth_unstable_by(count, order);
                    near.truncate(count);
                }
                near.sort_by(order);
                return near;
            }
            far = (far * 2.).min(most);
        }
    }

    /// The one at this place. Most of the skin in clothes has one.
    fn same(&self, point: Point) -> Option<usize> {
        let same = self.nearest(point, 1, 0.01).pop()?;
        Some(same.0)
    }

    /// The same body with its surface on this skin, wherever there is some. Around it that fades away.
    fn onto(&self, skin: &Grid) -> Self {
        let all = self.points.iter().zip(&self.ways);
        let far = all.map(|(at, way)| {
            let from = [0, 1, 2].map(|i| at[i] + way[i] * ASIDE);
            let far = skin.hit(from, way.map(|to| -to), 2. * ASIDE, true)?;
            Some(ASIDE - far)
        });
        let far: Vec<_> = far.collect();
        let known = self.only(|at| far[at].is_some());
        let points = self.points.iter().zip(&self.ways).enumerate();
        let points = points.map(|(own, (at, way))| {
            let by = far[own].unwrap_or_else(|| {
                let near = known.nearest(*at, PULL, FADES).into_iter();
                let near = near.filter(|(at, _)| dot(self.ways[*at], *way) > 0.);
                let (mut sum, mut all) = (0., 0.);
                for (at, away) in near {
                    let fades = 1. - away / FADES;
                    let share = fades / (away + 0.1);
                    sum += share;
                    all += share * fades * far[at].unwrap_or_default();
                }
                if sum > 0. { all / sum } else { 0. }
            });
            [0, 1, 2].map(|i| at[i] + way[i] * by)
        });
        Self::of(points.collect(), self.ways.clone()).unwrap_or_else(|| self.clone())
    }

    /// Without some of its points. The others keep their numbers.
    fn only(&self, keep: impl Fn(usize) -> bool) -> Self {
        let cells = self.cells.iter().filter(|(_, at)| keep(*at as usize));
        Self {
            points: self.points.clone(),
            ways: self.ways.clone(),
            cells: cells.copied().collect(),
        }
    }

    /// Which points take a point of the cloth along, and how much each of them counts. That never
    /// changes at once from one point of the cloth to the next, or it would get folds.
    pub fn pull(&self, point: Point) -> Vec<(usize, f32)> {
        if let Some(same) = self.same(point) {
            return vec![(same, 1.)];
        }
        let mut all = self.nearest(point, PULL + 1, FAR[1]);
        let Some((nearest, first)) = all.first().copied() else {
            return all;
        };
        let mut reach = first * 1.5 + 2.5;
        if let Some((_, next)) = all.get(PULL) {
            reach = reach.min(*next);
        }
        let way = self.ways[nearest];
        for (at, own) in &mut all {
            // An arm beside the waist looks the other way, and does not take its cloth along.
            let same = (1.5 + 2. * dot(way, self.ways[*at])).clamp(0., 1.);
            *own = same * (1. - *own / reach).max(0.) / (*own * *own + 0.0025);
        }
        let sum: f32 = all.iter().map(|(_, share)| share).sum();
        // All at the same distance.
        if sum <= 0. {
            return vec![(all[0].0, 1.)];
        }
        let less = ((FAR[1] - first) / (FAR[1] - FAR[0])).clamp(0., 1.);
        all.retain(|(_, share)| *share > 0.);
        all.iter_mut().for_each(|(_, share)| *share *= less / sum);
        all
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::make::make;
    use crate::plan::{Answers, plan};
    use crate::size::values;
    use std::{env, fs::File};

    /// A tube as a body, and a wider one around it as a dress. Both files of the dress have the body
    /// in the shape "Made".
    pub struct Data(pub PathBuf);

    impl Data {
        pub fn new(test: &str) -> Self {
            let data = Self(env::temp_dir().join(format!("atrium-{test}-{}", std::process::id())));
            let _ = fs::remove_dir_all(&data.0);
            let tool = "CalienteTools/BodySlide";
            for (file, own) in [
                (
                    "SliderSets/body.osp",
                    &include_bytes!("../tests/made/fit/body.osp")[..],
                ),
                (
                    "SliderPresets/body.xml",
                    include_bytes!("../tests/made/fit/body.xml"),
                ),
                (
                    "ShapeData/fit/body.nif",
                    include_bytes!("../tests/made/fit/body.nif"),
                ),
                (
                    "ShapeData/fit/body.osd",
                    include_bytes!("../tests/made/fit/body.osd"),
                ),
            ] {
                data.write(&format!("{tool}/{file}"), own);
            }
            data
        }

        pub fn write(&self, file: &str, own: &[u8]) {
            let file = self.0.join(file);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, own).unwrap();
        }

        fn dress(&self, name: &str, change: impl Fn(&mut Vec<u8>)) {
            let slim = &include_bytes!("../tests/made/fit/dress_0.nif")[..];
            let heavy = include_bytes!("../tests/made/fit/dress_1.nif");
            for (end, own) in [("0", slim), ("1", heavy)] {
                let mut own = own.to_vec();
                change(&mut own);
                self.write(&format!("meshes/{name}_{end}.nif"), &own);
            }
        }

        pub fn output(&self) -> PathBuf {
            self.0.join("output")
        }

        pub fn read(&self) -> Project {
            let mut project = Project::read(&self.0.join("CalienteTools/BodySlide")).unwrap();
            project.knows_meshes = true;
            project
        }

        /// The plan with the clothes, and which of them keep their shape.
        pub fn plan(&self, project: &Project, leave: &[String]) -> (Plan, Vec<String>) {
            self.plan_as("Mine", project, leave)
        }

        fn plan_as(
            &self,
            preset: &str,
            project: &Project,
            leave: &[String],
        ) -> (Plan, Vec<String>) {
            let answers = Answers {
                presets: vec![preset.into()],
                ..Answers::default()
            };
            let mut plan = plan(project, &answers, false);
            let stiff = add(project, &mut plan, leave, &self.output()).unwrap();
            (plan, stiff)
        }

        /// Which clothes follow the body, and which do not.
        fn found(&self, project: &Project) -> (Vec<String>, Vec<String>) {
            let (plan, stiff) = self.plan(project, &[]);
            let sets = plan.builds[0].sets.iter().filter(|set| set.fit.is_some());
            (sets.map(|set| set.output.clone()).collect(), stiff)
        }
    }

    impl Drop for Data {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn far(a: &[Point], b: &[Point]) -> f32 {
        assert_eq!(a.len(), b.len());
        let far = |(a, b): (&Point, &Point)| dot(less(*a, *b), less(*a, *b)).sqrt();
        a.iter().zip(b).map(far).fold(0., f32::max)
    }

    #[test]
    fn an_arm_beside_the_body_does_not_pull_its_cloth() {
        // The side of the body and that of an arm, which look at each other.
        let side = |x: f32| (0..100).map(move |n| [x, (n % 10) as f32, (n / 10) as f32]);
        let points: Vec<_> = side(0.).chain(side(3.)).collect();
        let squares = (0..90).filter(|n| n % 10 < 9);
        let triangles: Vec<_> = squares
            .flat_map(|n| {
                let arm = n + 100;
                [[n, n + 1, n + 10], [arm, arm + 10, arm + 1]]
            })
            .collect();
        let body = Near::new(points, &triangles).unwrap();
        for (x, is_arm) in [(1., false), (1.4, false), (1.6, true), (2.5, true)] {
            let pull = body.pull([x, 4.3, 4.6]);
            assert!(pull.iter().all(|(at, _)| (*at >= 100) == is_arm), "{x}");
            let sum: f32 = pull.iter().map(|(_, share)| share).sum();
            assert!((sum - 1.).abs() < 0.001, "{sum}");
        }
        // Far away, less and less goes along.
        let sum = |x| body.pull([x, 4., 4.]).iter().map(|own| own.1).sum::<f32>();
        assert!(sum(-20.) < sum(-15.) && sum(-15.) < 1. && sum(-40.) == 0.);
    }

    #[test]
    fn clothes_without_files_get_the_shape_of_the_body() {
        let data = Data::new("fit");
        data.dress("old/dress", |_| ());
        let project = data.read();
        let (plan, stiff) = data.plan(&project, &[]);
        assert_eq!(stiff, Vec::<String>::new());
        let build = &plan.builds[0];
        let [body, dress] = &build.sets[..] else {
            panic!("{:?}", build.sets);
        };
        assert_eq!(dress.name, "old\\dress");
        let values = values(build, &build.preset).unwrap();
        for set in [body, dress] {
            assert!(
                make(&project, build, set, &values, &data.output())
                    .unwrap()
                    .is_some()
            );
        }
        let read = |folder: &Path, file: &str| Mesh::read(&folder.join(file)).unwrap();
        let points = |mesh: &Mesh, at: usize| mesh.worn(&mesh.places[at]);
        for end in ["0", "1"] {
            let file = format!("meshes/old/dress_{end}.nif");
            let (old, new) = (read(&data.0, &file), read(&data.output(), &file));
            let body = "meshes/actors/character/character assets/femalebody";
            let body = points(&read(&data.output(), &format!("{body}_{end}.nif")), 0);
            assert!(far(&points(&new, 0), &body) < 0.001);
            // Each point of the dress is above the same one of the skin.
            let (skin, mut cloth) = (points(&old, 0), points(&old, 1));
            assert!(far(&skin, &body) > 2.);
            for (at, point) in cloth.iter_mut().enumerate() {
                let way = less(body[at], skin[at]);
                *point = [0, 1, 2].map(|i| point[i] + way[i]);
            }
            let far = far(&points(&new, 1), &cloth);
            assert!(far < 0.25, "{far}");
        }
        let morphs = fs::read(data.output().join("meshes/old/dress.tri")).unwrap();
        for name in ["Body", "Dress", "Waist", "Hips"] {
            assert!(morphs.windows(name.len()).any(|own| own == name.as_bytes()));
        }

        // Nothing moves for somebody with the shape that it was made in.
        let (plan, _) = data.plan_as("Made", &project, &[]);
        let build = &plan.builds[0];
        let values = crate::size::values(build, &build.preset).unwrap();
        assert!(
            make(&project, build, &build.sets[1], &values, &data.output())
                .unwrap()
                .is_some()
        );
        let through = crate::through::mend(&project, build, &build.sets[1], &data.output(), None);
        assert_eq!(through.unwrap(), None);
        for end in ["0", "1"] {
            let file = format!("meshes/old/dress_{end}.nif");
            let (old, new) = (read(&data.0, &file), read(&data.output(), &file));
            for at in [0, 1] {
                let far = far(&points(&new, at), &points(&old, at));
                assert!(far < 0.001, "{far}");
            }
        }
    }

    #[test]
    fn each_line_says_how_a_body_looks_like_another_one() {
        let lines = KNOWN.lines().filter(|line| !line.starts_with('#')).count();
        let all = known(|_| true);
        assert!(lines > 10 && all.len() == lines);
        let percent = |own: &Values| own[0] == own[1] && own[0].unwrap().abs() <= 100.;
        let mut own = all.iter().flat_map(|(_, both)| both);
        assert!(own.all(|own| own.values().all(percent)));
        assert_eq!(all.iter().filter(|(is_game, _)| *is_game).count(), 3);
        assert_eq!(known(|name| name.starts_with("UNPC ")).len(), 1);
    }

    #[test]
    fn a_shape_goes_to_the_skin_that_can_be_seen() {
        // A floor of 20 by 20, and a smaller one above a half of it.
        let floor = |wide: usize, high: f32| {
            let point = |at: usize| [(at / 21) as f32, (at % 21) as f32, high];
            let points: Vec<_> = (0..(wide + 1) * 21).map(point).collect();
            let fields = (0..wide * 21).filter(|at| at % 21 < 20);
            let corners = fields.flat_map(|at| [[at, at + 21, at + 1], [at + 1, at + 21, at + 22]]);
            (points, corners.collect::<Vec<_>>())
        };
        let (points, corners) = floor(20, 0.);
        let body = Near::new(points, &corners).unwrap();
        let (points, corners) = floor(8, 0.5);
        let skin = corners.iter().map(|all| all.map(|at| points[at]));
        let high = |at: usize| body.onto(&Grid::new(skin.clone()).unwrap()).points[at * 21 + 10][2];
        assert!((high(4) - 0.5).abs() < 0.001);
        assert!(high(9) < 0.5 && high(9) > high(11) && high(11) > 0.);
        assert_eq!(high(16), 0.);
    }

    #[test]
    fn a_damaged_triangle_is_left_out() {
        let mut file = include_bytes!("../tests/made/fit/body.nif").to_vec();
        let count = places(&file).unwrap()[0].triangles(&file).len();
        // The first one of this body, which is there twice.
        let first = [0, 1, 16].map(u16::to_le_bytes);
        let first = first.as_flattened();
        let at: Vec<_> = (0..file.len() - 6)
            .filter(|at| file[*at..].starts_with(first))
            .collect();
        at.iter().for_each(|at| file[*at..][..2].fill(0xff));
        let mesh = Mesh::of(file).unwrap();
        let place = &mesh.places[0];
        let triangles = place.triangles(&mesh.file);
        assert_eq!(triangles.len(), count - 1);
        assert!(Near::new(mesh.worn(place), &triangles).is_some());
    }

    #[test]
    fn a_hand_beside_the_hip_does_not_go_along_with_it() {
        let data = Data::new("fit-hand");
        // Its cloth hangs on the bone of an arm, and this body has none.
        data.dress("old/dress", |file| {
            let (bone, arm) = (b"NPC Pelvis [Pelv]", b"NPC L Forearm [L]");
            let at = file.windows(bone.len()).position(|own| own == bone);
            file[at.unwrap()..][..arm.len()].copy_from_slice(arm);
        });
        let project = data.read();
        let (plan, _) = data.plan(&project, &[]);
        let build = &plan.builds[0];
        let values = values(build, &build.preset).unwrap();
        let made = make(&project, build, &build.sets[1], &values, &data.output());
        assert!(made.unwrap().is_some());
        let read = |folder: &Path| {
            let mesh = Mesh::read(&folder.join("meshes/old/dress_1.nif")).unwrap();
            [0, 1].map(|at| mesh.worn(&mesh.places[at]))
        };
        let (old, new) = (read(&data.0), read(&data.output()));
        assert!(far(&old[0], &new[0]) > 2.);
        assert!(far(&old[1], &new[1]) < 0.001);
    }

    #[test]
    fn clothes_in_the_shape_of_the_game_follow_the_body() {
        let data = Data::new("fit-game");
        let slim = include_bytes!("../tests/made/fit/game_0.nif");
        let heavy = include_bytes!("../tests/made/fit/game_1.nif");
        // Skin that is too far from that shape is for another body, such as UNP.
        let mut others = [slim.to_vec(), heavy.to_vec()];
        for file in &mut others {
            for place in places(file).unwrap() {
                for (at, [x, y, _]) in place.points(file).into_iter().enumerate() {
                    place.shift(file, at, [x * 0.03, y * 0.03, 0.]);
                }
            }
        }
        for (name, [slim, heavy]) in [
            ("game/dress", [&slim[..], heavy]),
            // The mod has one mesh for both.
            ("game/one", [slim, slim]),
            ("unp/dress", [&others[0], &others[1]]),
        ] {
            data.write(&format!("meshes/{name}_0.nif"), slim);
            data.write(&format!("meshes/{name}_1.nif"), heavy);
        }
        let project = data.read();
        let (plan, stiff) = data.plan(&project, &[]);
        assert_eq!(stiff, ["meshes\\unp\\dress"]);
        let build = &plan.builds[0];
        let values = values(build, &build.preset).unwrap();
        for set in &build.sets {
            let made = make(&project, build, set, &values, &data.output());
            assert!(made.unwrap().is_some());
        }
        let read = |folder: &Path, file: &str| Mesh::read(&folder.join(file)).unwrap();
        let points = |mesh: &Mesh, at: usize| mesh.worn(&mesh.places[at]);
        for name in ["game/dress", "game/one"] {
            for end in ["0", "1"] {
                let body = "meshes/actors/character/character assets/femalebody";
                let body = points(&read(&data.output(), &format!("{body}_{end}.nif")), 0);
                let file = format!("meshes/{name}_{end}.nif");
                let (old, new) = (read(&data.0, &file), read(&data.output(), &file));
                assert!(far(&points(&old, 0), &body) > 3.);
                // As far from the body as it was from that of the game.
                let skin = far(&points(&new, 0), &body);
                assert!(skin < 0.35, "{name} {end}: {skin}");
                let cloth = far(&points(&new, 1), &body);
                assert!(cloth < 2., "{name} {end}: {cloth}");
            }
        }
    }

    #[test]
    fn clothes_in_archives_follow_the_body_too() {
        let data = Data::new("fit-packed");
        let game = [
            include_bytes!("../tests/made/fit/game_0.nif").to_vec(),
            include_bytes!("../tests/made/fit/game_1.nif").to_vec(),
        ];
        // Armour that shows no skin.
        let covered = game.clone().map(|file| {
            let hidden = |at: usize| {
                let mut file = file.clone();
                file[at] = 0;
                let all = places(&file)?;
                all.iter()
                    .all(|own| own.skin == Some(false))
                    .then_some(file)
            };
            let skin = (0..file.len() - 4).filter(|at| file[*at..][..4] == [5, 0, 0, 0]);
            skin.filter_map(hidden).next().unwrap()
        });
        let pack = |archive: &str, all: &[(&str, &[Vec<u8>; 2])]| {
            let files = all.iter().flat_map(|(name, [slim, heavy])| {
                let name = |end| format!("meshes\\armor\\{name}_{end}.nif");
                [(name(0), slim.clone()), (name(1), heavy.clone())]
            });
            let files: Vec<_> = files.collect();
            let files: Vec<_> = files.iter().map(|(a, b)| (&**a, b.clone())).collect();
            fs::write(data.0.join(archive), crate::made::archive(3, &files)).unwrap();
        };
        pack(
            "Skyrim - Meshes0.bsa",
            &[
                ("iron\\f\\cuirass", &game),
                ("plate\\f\\cuirass", &covered),
                ("plate\\m\\cuirass", &covered),
                ("iron\\m\\cuirass", &game),
                ("children\\f\\dress", &game),
                ("silk\\f\\robe", &covered),
                ("loose\\f\\robe", &game),
            ],
        );
        pack(
            "Silk.bsa",
            &[("silk\\f\\robe", &game), ("mod\\f\\plate", &covered)],
        );
        pack(
            "Off.bsa",
            &[("silk\\f\\robe", &covered), ("off\\f\\robe", &game)],
        );
        fs::write(data.0.join("Broken.bsa"), "BSA").unwrap();
        assert_eq!(nif::whole(&data.0.join("Silk.bsa")), None);
        data.dress("armor/loose/f/robe", |_| ());

        let read = || {
            let mut project = data.read();
            let plugins = ["Skyrim.esm", "Broken.esp", "silk.ESP"].map(str::to_owned);
            game::look_into(&mut project, &data.0, &plugins).unwrap();
            project
        };
        let project = read();
        // Those for men stay away from the women, also if nothing can be fitted for the men.
        let plan_of = || plan(&project, &Answers::default(), false);
        let (mut both, mut men) = (plan_of(), plan_of().builds.remove(0));
        men.body = bodies::BODIES
            .iter()
            .find(|own| own.name == "HIMBO")
            .unwrap();
        men.sets.clear();
        both.builds.push(men);
        add(&project, &mut both, &[], &data.output()).unwrap();
        let is_for_men = |set: &Set| set.name.contains("\\m\\");
        assert_eq!(both.builds[0].sets.len(), 5);
        assert!(!both.builds[0].sets.iter().any(is_for_men));

        let (plan, stiff) = data.plan(&project, &[]);
        // Nobody knows for whom a mod made armour without skin.
        assert_eq!(stiff, ["meshes\\armor\\mod\\f\\plate"]);
        let build = &plan.builds[0];
        let names: Vec<_> = build.sets[1..].iter().map(|set| &*set.name).collect();
        let robes = ["armor\\loose\\f\\robe", "armor\\silk\\f\\robe"];
        let plates = ["armor\\iron\\f\\cuirass", "armor\\plate\\f\\cuirass"];
        assert_eq!(names, [plates[0], robes[0], plates[1], robes[1]]);
        let owner = |set: &Set| project.owner(&set.path).map(|own| own.name.as_str());
        assert_eq!(owner(&build.sets[1]), Some("Skyrim"));
        assert_eq!(owner(&build.sets[4]), None);

        let values = values(build, &build.preset).unwrap();
        for set in &build.sets {
            let made = crate::via::with(&project, set, |set| {
                make(&project, build, set, &values, &data.output()).map(|own| own.map(|_| ()))
            });
            assert!(made.unwrap().is_some());
        }
        // How much room all of them need is not how much their archives take.
        let state = crate::state::State::read(&data.output()).unwrap();
        let files = build.sets.iter().flat_map(|set| {
            ["_0.nif", "_1.nif", ".tri"].map(|end| state.path(&(set.output.clone() + end)))
        });
        let files = files.filter_map(|file| fs::metadata(file).ok());
        let real = files.map(|file| file.len()).sum::<u64>();
        let room = crate::room(&project, &plan, &state);
        assert!(real <= room && room < real * 2, "{real} {room}");
        let points = |file: &str| {
            let mesh = Mesh::read(&data.output().join("meshes").join(file)).unwrap();
            mesh.worn(&mesh.places[0])
        };
        let body = points("actors/character/character assets/femalebody_1.nif");
        for name in ["iron/f/cuirass", "plate/f/cuirass", "silk/f/robe"] {
            let skin = far(&points(&format!("armor/{name}_1.nif")), &body);
            assert!(skin < 0.35, "{name}: {skin}");
        }

        // Only what is new in an archive is new.
        let prints = |project: &Project| -> Vec<_> {
            let (plan, _) = data.plan(project, &[]);
            plan.builds[0].sets.iter().map(|set| set.print).collect()
        };
        fs::create_dir_all(data.output()).unwrap();
        let before = prints(&project);
        pack(
            "Silk.bsa",
            &[("silk\\f\\robe", &[game[0].clone(), game[0].clone()])],
        );
        let now = prints(&read());
        assert_eq!(now[..4], before[..4]);
        assert_ne!(now[4], before[4]);

        // A mod that only mends armour of the game has it in the same shape, and one for another body
        // has not.
        let plate = "meshes\\armor\\plate\\f\\cuirass".to_owned();
        let is_fitted = |own: &[Vec<u8>; 2]| {
            pack("Silk.bsa", &[("plate\\f\\cuirass", own)]);
            let (fitted, stiff) = data.found(&read());
            assert_ne!(fitted.contains(&plate), stiff.contains(&plate));
            fitted.contains(&plate)
        };
        assert!(is_fitted(&covered));
        let other = covered.clone().map(|mut file| {
            for place in places(&file).unwrap() {
                for at in (0..place.count()).step_by(5) {
                    place.shift(&mut file, at, [1., 0., 0.]);
                }
            }
            file
        });
        assert!(!is_fitted(&other));
    }

    #[test]
    fn only_what_was_made_for_the_body_follows_it() {
        let data = Data::new("fit-who");
        let all = |names: &[&str]| -> Vec<_> { names.iter().map(|&own| own.into()).collect() };
        data.dress("old/dress", |_| ());
        data.dress("children/dress", |_| ());
        // Skin for a body that is a little wider, and a mesh that was cut off.
        data.dress("other/dress", |file| {
            for place in places(file).unwrap() {
                for (at, [x, y, _]) in place.points(file).into_iter().enumerate() {
                    place.shift(file, at, [x * 0.05, y * 0.05, 0.]);
                }
            }
        });
        data.dress("half/dress", |file| file.truncate(file.len() / 2));
        let fits = all(&["meshes\\old\\dress"]);
        let stiff = all(&["meshes\\half\\dress", "meshes\\other\\dress"]);
        let mut project = data.read();
        assert_eq!(data.found(&project), (fits.clone(), stiff.clone()));

        // The next time it only asks what it noted.
        fs::create_dir_all(data.output()).unwrap();
        assert_eq!(data.found(&project), (fits.clone(), stiff.clone()));
        let noted = data.output().join(FILE);
        let text = fs::read_to_string(&noted).unwrap();
        let (start, end) = text.split_once(" stiff meshes\\other").unwrap();
        fs::write(&noted, format!("{start} other meshes\\other{end}")).unwrap();
        assert_eq!(data.found(&project).1, stiff[..1]);
        // A note that somebody broke.
        fs::write(&noted, text.replace(" 0/", " 7/")).unwrap();
        assert_eq!(data.found(&project), (fits.clone(), stiff.clone()));
        fs::write(&noted, text.replace(" 0/", " 0/9")).unwrap();
        let (plan, _) = data.plan(&project, &[]);
        assert!(Change::of(&project, &plan.builds[0].sets[1]).is_err());
        fs::remove_file(&noted).unwrap();

        // The same files with another time are not new, but others are.
        let now = || data.plan(&project, &[]).0.builds[0].sets[1].print;
        let print = now();
        let file = data.0.join("meshes/old/dress_1.nif");
        let own = File::options().write(true).open(&file).unwrap();
        own.set_modified(UNIX_EPOCH).unwrap();
        drop(own);
        assert_eq!(now(), print);
        fs::copy(data.0.join("meshes/old/dress_0.nif"), &file).unwrap();
        assert_ne!(now(), print);
        data.dress("old/dress", |_| ());
        assert_eq!(now(), print);

        let (plan, _) = data.plan(&project, &["Meshes\\Old\\Dress".into()]);
        assert_eq!((plan.left.len(), plan.builds[0].sets.len()), (1, 1));

        // It can be from the last build.
        project.knows_meshes = false;
        let (none, all_stiff) = data.found(&project);
        assert_eq!((none.len(), all_stiff.len()), (0, 3));

        // Somebody with another body wears them.
        project.knows_meshes = true;
        let of = |file: &str| {
            let (place, name) = (0, "Mira".to_owned());
            (
                format!("meshes/{file}_1.nif"),
                crate::project::Mod { place, name },
            )
        };
        project.mods = [of("old/dress"), of("mira/femalebody")].into();
        data.dress("mira/femalebody", |_| ());
        assert_eq!(data.found(&project).0, all(&[]));
    }
}
