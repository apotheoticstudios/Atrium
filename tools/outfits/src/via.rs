//! Outfits that were only made for another body. The bodies for women come from two families, CBBE and
//! UNP, and both have sliders for one common shape. An outfit is built in this shape by its own sliders
//! and gets the skin of the own body, since a texture lies in another way on the skin of the other
//! family. From there it goes along with the own body, as the finished clothes in `fit.rs` do.
use crate::blocks::{Nif, Pull, Shape};
use crate::fit::{Body, Form, Mesh, Near, body};
use crate::make::files;
use crate::mesh::Point;
use crate::project::{Fit, Project, Set};
use crate::shape::{Change, Place};
use crate::through::{Grid, ways};
use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::{env, fs, io, process};

/// This near, the skin of both bodies is at the same place, in units of 1.43 cm.
const NEAR: f32 = 1.;
/// The same for both bodies without any sliders. Often the sliders of the skin in an outfit are in the
/// files of the other body, and these are only there with that body.
const THIN: f32 = 3.2;
/// So many points of some skin are enough to know whether it is the body, or hands and feet.
const FEW: usize = 400;
/// The skin that says how a point moves is not further away than this.
const REACH: f32 = 6.;
/// So near to the end of the body, its skin moves more and more as the hands, feet and head do.
const SEAM: f32 = 4.;
/// The number of the body among the parts that clothes can cover.
const BODY: u16 = 32;

/// Does this with the set. One for another body is made ready for that first. `None` if it cannot be.
pub fn with<T>(
    project: &Project,
    set: &Set,
    then: impl FnOnce(&Set) -> io::Result<Option<T>>,
) -> io::Result<Option<T>> {
    if set.via.is_none() {
        return then(set);
    }
    let Some((mut set, meshes)) = ready(project, set) else {
        return Ok(None);
    };
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let next = NEXT.fetch_add(1, Ordering::Relaxed);
    let folder = env::temp_dir().join(format!("atrium-via-{}-{next}", process::id()));
    fs::create_dir_all(&folder)?;
    let files = ["0.nif", "1.nif"].map(|file| folder.join(file));
    let mut both = files.iter().zip(&meshes);
    let written = both.try_for_each(|(file, own)| fs::write(file, own));
    if let Some(fit) = &mut set.fit {
        fit.meshes = files;
    }
    let done = written.and_then(|()| then(&set));
    let _ = fs::remove_dir_all(&folder);
    done
}

/// The set as one of finished clothes for the own body, and its meshes for somebody slim and somebody
/// heavy, in the common shape.
fn ready(project: &Project, set: &Set) -> Option<(Set, [Vec<u8>; 2])> {
    let via = set.via.as_ref()?;
    let fit = via.fit.as_ref()?;
    let body = body(project, &fit.body, &fit.presets, fit.print)?;
    let common = body.common.as_ref()?;
    // Its sliders are those of the other body, and so would its morphs be.
    let mut plain = set.clone();
    plain.morphs = false;
    let source = fs::read(project.shapes(set)?).ok()?;
    let change = Change::of(project, &plain).ok()?;
    let values = via.sliders.iter();
    let values = values.map(|name| ((*name).to_owned(), [Some(100.); 2]));
    let all = files(&source, &plain, &change, &values.collect(), String::new())?;
    let mut all = all.into_iter().map(|(_, file)| file);
    let slim = all.next()?;
    let heavy = all.next().unwrap_or_else(|| slim.clone());
    let mut light = set.light.clone();
    let moved = |shape: &str| {
        let mut all = change.sliders(shape).iter();
        all.any(|(name, own)| via.sliders.contains(&&**name) && !own.moves.is_empty())
    };
    let form = &common.shapes[usize::from(via.sliders.is_empty())];
    let skin = Skin::of(&heavy, &body, form, moved);
    let meshes = match &skin {
        Some(skin) => {
            light.remove(&skin.name);
            let name = String::from_utf8_lossy(&common.skin.name);
            let own = fit.body.light.get(&*name);
            light.extend(own.map(|own| (skin.name.clone(), *own)));
            [skin.on(&slim)?, skin.on(&heavy)?]
        }
        None => [slim, heavy],
    };
    let fit = Fit {
        worn: [form.at; 2],
        skin: skin.map(|skin| skin.name),
        ..fit.clone()
    };
    let mut set = set.clone();
    (set.fit, set.via, set.light) = (Some(fit), None, light);
    Some((set, meshes))
}

/// The skin of the own body where an outfit shows some, and the shapes that it takes the place of.
struct Skin {
    /// Files for physics find it by this, so it is the one that was there.
    name: String,
    old: Vec<String>,
    /// The mesh of the body, and its skin without all that the outfit hides.
    own: (Nif, Shape),
    /// As the skin that was there, above all if its cloth does not swing.
    pulls: Vec<Pull>,
    limbs: Vec<u16>,
}

impl Skin {
    /// `None` if the outfit has no skin of the body. `moved` says whether a shape has come into the
    /// common shape, and `form` is the one that the new skin gets.
    fn of(heavy: &[u8], body: &Body, form: &Form, moved: impl Fn(&str) -> bool) -> Option<Self> {
        let own = body.common.as_ref()?;
        let outfit = Mesh::of(heavy.to_vec())?;
        // Each with the shape of the own body that is like it, and how far away that is at most.
        let all = outfit
            .places
            .iter()
            .filter(|place| place.skin == Some(true));
        let all = all.map(|place| {
            let (shape, far) = if moved(&place.name) {
                (0, NEAR)
            } else {
                (1, THIN)
            };
            (place, outfit.worn(place), &own.shapes[shape], far)
        });
        let is_body = |(place, points, form, far): &(&Place, Vec<Point>, &Form, f32)| {
            let ways = ways(points, &place.triangles(&outfit.file));
            let all = points.iter().zip(ways).step_by(points.len() / FEW + 1);
            let on = all
                .clone()
                .filter(|(at, (way, _))| form.surface.is_beside(**at, *way, *far));
            on.count() * 2 > all.count()
        };
        let mut old: Vec<_> = all.filter(is_body).collect();
        old.sort_by_key(|(place, ..)| Reverse(place.count()));
        let nif = Nif::read(heavy)?;
        let shapes = nif.shapes()?;
        let (mut mesh, mut skin) = (own.mesh.clone(), own.skin.clone());
        // What is right above or below the skin that was there, and the nearest old skin of each point.
        let mut gone = vec![true; skin.count()];
        let mut next = vec![(f32::MAX, Pull::new(), BODY); skin.count()];
        for (shape, (place, points, form, far)) in old.iter().enumerate() {
            let near = body.worn.get(form.at)?;
            let triangles = place.triangles(&outfit.file);
            let before = Grid::new(triangles.iter().map(|all| all.map(|at| points[at])))?;
            let own = shapes
                .iter()
                .find(|own| own.name == place.name.as_bytes())?;
            let (pulls, limbs, edge) = (nif.pulls(own)?, nif.limbs(own), edge(points, &triangles));
            let points = Near::new(points.clone(), &triangles)?;
            for corners in skin.triangles() {
                let corners = corners.map(usize::from);
                let of = |i: usize| corners.iter().map(|at| near.points[*at][i]).sum::<f32>();
                let middle = [0, 1, 2].map(|i| of(i) / 3.);
                // Where the skin is finely shaped, no straight line leads to the other one.
                let is_over = || {
                    let next = points.nearest(middle, 1, *far).pop();
                    next.is_some_and(|(at, _)| !edge.contains(&place_of(points.points[at])))
                };
                if before.is_beside(middle, near.ways[corners[0]], *far) || is_over() {
                    corners.iter().for_each(|at| gone[*at] = false);
                }
            }
            for (at, next) in next.iter_mut().enumerate().filter(|(at, _)| !gone[*at]) {
                let Some((old, far)) = points.nearest(near.points[at], 1, REACH).pop() else {
                    continue;
                };
                if far < next.0 {
                    let all = points.pull(near.points[at]).into_iter();
                    let all = all.flat_map(|(old, share)| {
                        let pulls = pulls[old].iter();
                        pulls.map(move |(bone, much)| (shape, *bone, much * share))
                    });
                    *next = (far, all.collect(), limbs.get(old).copied().unwrap_or(BODY));
                }
            }
        }
        // The own hands, feet and head move as the own body does where they meet it.
        let mut known = HashMap::new();
        for (shape, (place, ..)) in old.iter().enumerate() {
            let own = shapes
                .iter()
                .find(|own| own.name == place.name.as_bytes())?;
            for (bone, name) in nif.bones(own)?.into_iter().enumerate() {
                known.entry(name).or_insert((shape, bone));
            }
        }
        let names = own.mesh.bones(&own.skin)?;
        let near = &body.worn[form.at];
        let triangles: Vec<_> = skin
            .triangles()
            .iter()
            .map(|all| all.map(usize::from))
            .collect();
        let ends = edge(&near.points, &triangles);
        let ends = near
            .points
            .iter()
            .filter(|at| ends.contains(&place_of(**at)));
        let ends = Near::new(ends.copied().collect(), &[])?;
        for (at, pulls) in own.mesh.pulls(&own.skin)?.into_iter().enumerate() {
            let Some((_, far)) = ends.nearest(near.points[at], 1, SEAM).pop() else {
                continue;
            };
            let share = 1. - far / SEAM;
            let pulls = pulls.into_iter().map(|(bone, much)| {
                let (shape, bone) = known.get(names.get(bone)?)?;
                Some((*shape, *bone, much * share))
            });
            let old = &mut next[at].1;
            if let (Some(pulls), false) = (pulls.collect::<Option<Pull>>(), old.is_empty()) {
                let sum: f32 = old.iter().map(|own| own.2).sum();
                old.iter_mut().for_each(|own| own.2 *= (1. - share) / sum);
                old.extend(pulls);
            }
        }
        // Nothing of the old skin is near enough to say how these move.
        for (gone, next) in gone.iter_mut().zip(&next) {
            *gone |= next.1.is_empty();
        }
        if !gone.contains(&false) {
            return None;
        }
        skin.place(body.worn[form.at].points.clone());
        mesh.cut(&mut skin, &gone)?;
        let next = next.into_iter().zip(gone).filter(|(_, gone)| !gone);
        let (pulls, limbs) = next.map(|((_, pulls, limb), _)| (pulls, limb)).unzip();
        Some(Self {
            name: old.first()?.0.name.clone(),
            old: old.iter().map(|(place, ..)| place.name.clone()).collect(),
            own: (mesh, skin),
            pulls,
            limbs,
        })
    }

    /// A mesh with this skin.
    fn on(&self, file: &[u8]) -> Option<Vec<u8>> {
        let mut nif = Nif::read(file)?;
        let shapes = nif.shapes()?;
        let old = self.old.iter().map(|name| {
            let mut all = shapes.iter();
            all.find(|own| own.name == name.as_bytes()).cloned()
        });
        let old: Vec<_> = old.collect::<Option<_>>()?;
        nif.swap(&old, (&self.own.0, &self.own.1), &self.pulls, &self.limbs)?;
        Some(nif.write())
    }
}

/// The same for two points at the same place, which a texture has at its seams.
fn place_of(point: Point) -> [i32; 3] {
    point.map(|at| (at * 1000.).round() as i32)
}

/// Where some skin ends.
fn edge(points: &[Point], triangles: &[[usize; 3]]) -> HashSet<[i32; 3]> {
    let mut lines = HashMap::new();
    for corners in triangles {
        let [a, b, c] = corners.map(|at| place_of(points[at]));
        for (one, other) in [(a, b), (b, c), (c, a)] {
            let line = (one.min(other), one.max(other));
            *lines.entry(line).or_insert(0) += 1;
        }
    }
    let ends = lines.into_iter().filter(|(_, count)| *count == 1);
    ends.flat_map(|((one, other), _)| [one, other]).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fit::{add, tests::Data};
    use crate::make::make;
    use crate::plan::{self, Answers};
    use crate::size::values;
    use crate::through::{dot, less};

    fn data(test: &str) -> Data {
        let data = Data::new(test);
        let tool = "CalienteTools/BodySlide";
        for (file, own) in [
            (
                "SliderSets/other.osp",
                &include_bytes!("../tests/made/fit/other.osp")[..],
            ),
            (
                "ShapeData/fit/other.nif",
                include_bytes!("../tests/made/fit/other.nif"),
            ),
            (
                "ShapeData/fit/other.osd",
                include_bytes!("../tests/made/fit/other.osd"),
            ),
            (
                "ShapeData/fit/skin.osd",
                include_bytes!("../tests/made/fit/skin.osd"),
            ),
        ] {
            data.write(&format!("{tool}/{file}"), own);
        }
        data
    }

    #[test]
    fn an_outfit_for_another_body_gets_the_skin_and_shape_of_the_own_one() {
        let data = data("via");
        let project = data.read();
        let (plan, _) = data.plan(&project, &[]);
        let [build] = &plan.builds[..] else {
            panic!("{:?}", plan.builds);
        };
        let of = |set: &Set| (set.name.clone(), set.via.as_ref().map(|via| via.from));
        let all: Vec<_> = build.sets.iter().map(of).collect();
        let other = |name: &str| (name.to_owned(), Some("BHUNP"));
        assert_eq!(all[0], ("CBBE 3BA Body".into(), None));
        let others = ["BHUNP Dress", "BHUNP Gloves", "BHUNP Thin Dress"];
        assert_eq!(all[1..], others.map(other));
        // Nothing says how this one gets into the common shape. And children are never built.
        let robe = (
            "meshes\\via\\robe".to_owned(),
            vec!["BHUNP Robe".to_owned()],
        );
        assert_eq!(plan.without, [robe]);
        assert_eq!(plan.children, ["meshes\\via\\childdress"]);

        let values = values(build).unwrap();
        for set in &build.sets {
            let mut folder = None;
            let made = with(&project, set, |own| {
                folder = own.fit.as_ref().map(|fit| fit.meshes[0].clone());
                make(&project, build, own, &values, &data.output()).map(|own| own.map(|_| ()))
            });
            assert_eq!(made.unwrap(), Some(()));
            assert!(folder.is_none_or(|file| !file.parent().unwrap().exists()));
        }
        let read = |file: &str| {
            let file = fs::read(data.output().join("meshes").join(file)).unwrap();
            Mesh::of(file).unwrap()
        };
        for end in ["0", "1"] {
            let body = read(&format!(
                "actors/character/character assets/femalebody_{end}.nif"
            ));
            let (place, points) = (&body.places[0], body.worn(&body.places[0]));
            let near = Near::new(points, &place.triangles(&body.file)).unwrap();
            for name in ["dress", "thin", "gloves"] {
                let mesh = read(&format!("via/{name}_{end}.nif"));
                let place = |name: &str| mesh.places.iter().find(|own| own.name == name).unwrap();
                let (skin, dress) = (place("BaseShape"), place("Dress"));
                assert_eq!((skin.skin, mesh.places.len()), (Some(true), 2));
                // Only where the outfit had some, and exactly that of the body.
                let skin = mesh.worn(skin);
                assert!((6..=8).contains(&(skin.len() / 16)), "{}", skin.len());
                for point in skin {
                    assert!(point[2] > 78.);
                    assert!(!near.nearest(point, 1, 0.001).is_empty());
                }
                // It was made 1.5 above the skin. Both are round in another way, so single points differ.
                let wrong = mesh.worn(dress).into_iter().map(|point| {
                    let (at, _) = near.nearest(point, 1, 9.).pop().unwrap();
                    (dot(less(point, near.points[at]), near.ways[at]) - 1.5).abs()
                });
                let (most, sum) = wrong
                    .clone()
                    .fold((0_f32, 0.), |(most, sum), own| (most.max(own), sum + own));
                let mean = sum / wrong.count() as f32;
                // The common shape is not known for the gloves.
                let good = if name == "gloves" { 1. } else { 0.25 };
                assert!(mean < good && most < 4. * good, "{name}: {mean} {most}");
                let nif = Nif::read(&mesh.file).unwrap();
                let shapes = nif.shapes().unwrap();
                let skin = shapes.iter().find(|own| own.name == b"BaseShape").unwrap();
                assert!(nif.limbs(skin).iter().all(|limb| *limb == 49));
                let has = |text: &str| {
                    let mut all = mesh.file.windows(text.len());
                    all.any(|own| own == text.as_bytes())
                };
                assert!(!has("made\\other.dds"));
                // It moves with the bones that the outfit has, and not with those of the body.
                assert!(!has("NPC Pelvis [Pelv]"));
                assert_eq!(nif.bones(skin).unwrap(), [b"NPC Spine [Spn0]"]);
                let pulls = nif.pulls(skin).unwrap();
                assert!(pulls.iter().all(|own| own[..] == [(0, 1.)]));
            }
        }
        let morphs = fs::read(data.output().join("meshes/via/dress.tri")).unwrap();
        for name in ["BaseShape", "Dress", "Waist"] {
            assert!(morphs.windows(name.len()).any(|own| own == name.as_bytes()));
        }

        // Without a body there is nothing that it could go along with.
        let body = "meshes\\actors\\character\\character assets\\femalebody";
        let answers = Answers {
            leave: vec![body.into()],
            ..Answers::default()
        };
        let mut plan = plan::plan(&project, &answers, false);
        add(&project, &mut plan, &answers.leave, &data.output()).unwrap();
        assert!(plan.builds.iter().all(|build| build.sets.is_empty()));
        assert_eq!(plan.without.len(), 4);
    }
}
