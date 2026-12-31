//! Compares bodies, skin, skeletons and presets in a Data folder. It opens only files with the
//! names that adults have. Children have files of their own, and these are never read.
use crate::files::{Files, Place, below};
use crate::list::ENGINE;
use crate::nif::{self, Mesh};
use crate::others;
use crate::presets;
use atrium_plugins::Data;
use shared::bodies::{Body, Sex, is_for_children, named_in};
use shared::project::{Preset, Project, Set, presets_in};
use shared::{bodies_of_preset, installed};
use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Debug, Default)]
pub struct Report {
    /// One line for women and one for men.
    pub bodies: Vec<String>,
    /// Certain: it was read in the files.
    pub wrong: Vec<String>,
    /// The same, but it is right again once the body has been built.
    pub build: Vec<String>,
    /// A guess, from names or from what most mods do.
    pub look: Vec<String>,
    pub open: Vec<String>,
    /// Settings of other mods that nobody can read.
    pub damaged: Vec<String>,
    /// The kind of body that women and men have, if it is known.
    pub families: Vec<(Sex, &'static str)>,
    /// Who has the body of the game for sure. It has no morphs, so its shape cannot change.
    pub of_game: Vec<Sex>,
    /// The packs for OSkin NG. Their folders have the names that its menu shows.
    pub packs: Vec<String>,
}

/// Bodies of one family share the layout of the skin and most sliders. The others are left out,
/// since nobody has tested what they can share.
fn family(body: &Body) -> Option<&'static str> {
    match body.name {
        "CBBE" | "3BA" => Some("CBBE or 3BA"),
        "UNP" | "BHUNP" => Some("UNP or BHUNP"),
        name @ ("HIMBO" | "SOS" | "SAM") => Some(name),
        _ => None,
    }
}

/// Morphs that only one family has. Compared in the slider sets of 3BA and BHUNP 4.
fn family_of_morphs(shapes: &[(String, Vec<String>)]) -> Option<&'static str> {
    let has = |wanted: &[&str]| {
        let mut names = shapes.iter().flat_map(|(_, names)| names);
        names.any(|name| wanted.contains(&name.as_str()))
    };
    match (
        has(&["BreastsNewSH", "VanillaSSEHi"]),
        has(&["BreastsSH", "BreastsSSH", "BreastGravity"]),
    ) {
        (true, false) => Some("CBBE or 3BA"),
        (false, true) => Some("UNP or BHUNP"),
        _ => None,
    }
}

/// What BodySlide has, with the presets that are there after the next deploy, and none that are gone.
/// shortcut: without the slider sets of a new body, since the outfit builder reads them from one
/// folder. Sliders that are not at 0 by themselves are a little off until its deploy.
pub fn bodyslide(data: &Data) -> io::Result<Project> {
    const PRESETS: &str = "CalienteTools/BodySlide/SliderPresets";
    let folder = data.folder.join(PRESETS);
    let mut project = Project::read(folder.parent().unwrap_or(&folder))?;
    project.sets.retain(|set| place(data, &set.path).is_some());
    let stays = |preset: &Preset| place(data, &preset.file).as_ref() == Some(&preset.file);
    project.presets.retain(stays);
    for (name, place) in data.files(PRESETS)? {
        let file = folder.join(&name);
        if file != place && name.to_lowercase().ends_with(".xml") {
            let new = presets_in(&place)?.into_iter();
            project.presets.extend(new.map(|preset| Preset {
                file: file.clone(),
                ..preset
            }));
        }
    }
    // As they stand after the deploy.
    let by_name = |preset: &Preset| preset.file.to_string_lossy().to_lowercase();
    project.presets.sort_by_cached_key(by_name);
    Ok(project)
}

/// Where a file of Data is now, by its path in Data. None if it will be gone.
pub fn place(data: &Data, file: &Path) -> Option<PathBuf> {
    let inside = file.strip_prefix(&data.folder).unwrap_or(file);
    data.find(&inside.to_string_lossy())
}

pub fn check(files: &Files, project: &Project, skins: &[String]) -> io::Result<Report> {
    let mut report = Report {
        open: files.open.clone(),
        damaged: others::damaged(&files.data)?,
        ..Report::default()
    };
    let named = !skins.is_empty();
    let mut skins = skins.to_vec();
    report.packs = skin_packs(files)?;
    skins.extend(report.packs.iter().cloned());
    for (sex, people, word) in [(Sex::Female, "Women", "female"), (Sex::Male, "Men", "male")] {
        let mut check = Check {
            files,
            report: &mut report,
            sex,
            people,
            word,
        };
        check.all(project, &skins, named)?;
    }
    if [OBODY, AUTOBODY].iter().all(|dll| files.has(dll)) {
        let why = "both change the shape of the same people, and that adds up. Keep one of them";
        report.wrong.push(format!("OBody NG and AutoBody AE {why}"));
    }
    Ok(report)
}

const XPMSSE: &str = "Install XP32 Maximum Skeleton (XPMSSE)";
/// No mod brings a skeleton for a body that moves.
pub const NO_SKELETON: &str = "The body moves with physics, and that needs XP32 Maximum Skeleton";
const OBODY: &str = "SKSE\\Plugins\\OBody.dll";
const AUTOBODY: &str = "SKSE\\Plugins\\autoBodyAE.dll";

fn skin_packs(files: &Files) -> io::Result<Vec<String>> {
    let loose = files.data.files_below("textures/OSkin")?;
    let loose = loose.iter().filter_map(|(file, _)| file.split_once('/'));
    let mut packs: Vec<_> = loose.map(|(pack, _)| pack.to_owned()).collect();
    for file in files.archives.keys() {
        let inside = file.strip_prefix("textures\\oskin\\");
        if let Some((pack, _)) = inside.and_then(|file| file.split_once('\\')) {
            packs.push(pack.to_owned());
        }
    }
    packs.sort_by_key(|pack| pack.to_lowercase());
    packs.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    Ok(packs)
}

struct Check<'a> {
    files: &'a Files,
    report: &'a mut Report,
    sex: Sex,
    people: &'static str,
    word: &'static str,
}

impl Check<'_> {
    fn all(&mut self, project: &Project, skins: &[String], named: bool) -> io::Result<()> {
        let (people, word) = (self.people, self.word);
        let before = self.report.build.len();
        if self.are_mods("body") == [false, false] {
            let place = |weight| self.files.place(&self.mesh("body", weight));
            if [0, 1].map(place) == [Place::Game, Place::Game] {
                self.report.of_game.push(self.sex);
            }
            self.report
                .bodies
                .push(format!("{people}: the body of the game"));
            return Ok(());
        }
        let (mut meshes, mut of_game) = (Vec::new(), Vec::new());
        for part in ["body", "hands", "feet"] {
            match self.are_mods(part) {
                [true, true] => (),
                [false, false] => of_game.push(format!("{word}{part}")),
                _ => self.report.build.push(format!(
                    "{people}: {word}{part}_0.nif and {word}{part}_1.nif belong together, but only \
                     one of them is from a mod"
                )),
            }
            let pair = [self.load(part, 0)?, self.load(part, 1)?];
            if let [Some(slim), Some(heavy)] = &pair
                && slim.version == heavy.version
                && (slim.shapes.len(), &slim.points) != (heavy.shapes.len(), &heavy.points)
            {
                self.report.build.push(format!(
                    "{people}: {word}{part}_0.nif and {word}{part}_1.nif are from two different bodies"
                ));
            }
            meshes.extend(pair.into_iter().flatten().map(|mesh| (part, mesh)));
        }
        if !of_game.is_empty() {
            self.report.look.push(format!(
                "{people}: no mod brings {}. Those of the game may not meet the body",
                of_game.join(" and ")
            ));
        }
        self.skeletons(&meshes)?;
        self.textures(&meshes);
        let family = self.body(&meshes, project)?;
        self.skin(named);
        if let Some(family) = family {
            self.report.families.push((self.sex, family));
            self.names(family, project, skins);
        }
        self.stuck(project, before)
    }

    /// What BodySlide can build this body from.
    fn sets<'p>(&self, project: &'p Project) -> Vec<&'p Set> {
        let body = format!("\\character assets\\{}body", self.word);
        let sets = project.sets.iter();
        sets.filter(|set| set.key().ends_with(&body)).collect()
    }

    /// Without files for the body, another build does not repair what is wrong with it.
    fn stuck(&mut self, project: &Project, before: usize) -> io::Result<()> {
        let data = &self.files.data;
        // Those of a mod that is not deployed yet are not read, and could be the right ones.
        let mut sets = data
            .files_below("CalienteTools/BodySlide/SliderSets")?
            .into_iter();
        let waits = sets.any(|(_, path)| !path.starts_with(&data.folder));
        if self.sets(project).is_empty() && !waits {
            let why = "BodySlide has no files to build this body. Install a body mod that has them";
            let lines = self.report.build.drain(before..);
            let lines = lines.map(|line| format!("{line}. {why}"));
            self.report.wrong.extend(lines);
        }
        Ok(())
    }

    fn mesh(&self, part: &str, weight: usize) -> String {
        let word = self.word;
        format!("meshes\\actors\\character\\character assets\\{word}{part}_{weight}.nif")
    }

    /// Whether a mod brings the slim and the heavy mesh.
    fn are_mods(&self, part: &str) -> [bool; 2] {
        [0, 1].map(|weight| self.files.place(&self.mesh(part, weight)).is_mod())
    }

    fn load(&mut self, part: &str, weight: usize) -> io::Result<Option<Mesh>> {
        let file = self.mesh(part, weight);
        let mesh = self.read(&file, nif::read)?;
        if mesh.as_ref().is_some_and(|mesh| mesh.version == 83) {
            self.report.wrong.push(format!(
                "{} is for the Skyrim of 2011, and can stop this one. Look for a version of its mod \
                 for Special Edition",
                short(&file)
            ));
        }
        Ok(mesh)
    }

    /// Reads a file of a mod. `None` if there is none, or if it is damaged, which goes into the
    /// report.
    fn read<T>(&mut self, file: &str, read: fn(&[u8]) -> Option<T>) -> io::Result<Option<T>> {
        if !self.files.place(file).is_mod() {
            return Ok(None);
        }
        let mut content = None;
        let name = BTreeSet::from([file.to_lowercase()]);
        self.files
            .read_all(&name, |_, bytes| content = Some(read(bytes)))?;
        let Some(content) = content else {
            let why = format!("{} is in an archive that cannot be unpacked", short(file));
            self.report.open.push(why);
            return Ok(None);
        };
        if content.is_none() {
            let why = format!(
                "{} is damaged or not for Skyrim. Install its mod again",
                short(file)
            );
            self.report.wrong.push(why);
        }
        Ok(content)
    }

    fn skeletons(&mut self, meshes: &[(&str, Mesh)]) -> io::Result<()> {
        // The game does not care about upper and lower case in names.
        let bones: BTreeSet<_> = meshes
            .iter()
            .flat_map(|(_, mesh)| &mesh.bones)
            .map(|bone| bone.to_lowercase())
            .collect();
        let names = match self.sex {
            Sex::Female => [
                " female\\skeleton_female.nif",
                " female\\skeletonbeast_female.nif",
            ],
            Sex::Male => ["\\skeleton.nif", "\\skeletonbeast.nif"],
        };
        let mut lacking = Vec::new();
        for name in names {
            let file = format!("meshes\\actors\\character\\character assets{name}");
            if let Some(skeleton) = self.read(&file, nif::read)? {
                let has: BTreeSet<_> = skeleton.nodes.iter().map(|n| n.to_lowercase()).collect();
                if !bones.is_subset(&has) {
                    lacking.push(short(&file).to_string());
                }
            } else if !self.files.place(&file).is_mod()
                && bones.iter().any(|b| has_physics(b))
                && !self.report.wrong.iter().any(|line| line == NO_SKELETON)
            {
                self.report.wrong.push(NO_SKELETON.into());
            }
        }
        if !lacking.is_empty() {
            self.report.wrong.push(format!(
                "Bones that move the body are missing in {}. {XPMSSE}, and let its files win",
                lacking.join(" and ")
            ));
        }
        Ok(())
    }

    fn textures(&mut self, meshes: &[(&str, Mesh)]) {
        let all: BTreeSet<_> = meshes
            .iter()
            .flat_map(|(_, mesh)| &mesh.textures)
            .map(|texture| below("textures", texture))
            .filter(|texture| self.files.is_missing(texture))
            .collect();
        let people = self.people;
        let line = |file| {
            format!(
                "{people}: the body uses {file}, which is not there, so it can look purple. The mod \
                 of the body or the skin is not complete"
            )
        };
        self.report.wrong.extend(all.into_iter().map(line));
    }

    /// Finds out which body it is, and whether its parts agree about it.
    fn body(
        &mut self,
        meshes: &[(&str, Mesh)],
        project: &Project,
    ) -> io::Result<Option<&'static str>> {
        let (people, word) = (self.people, self.word);
        let bodies: Vec<_> = meshes.iter().filter(|(part, _)| *part == "body").collect();
        let shapes: Vec<_> = bodies.iter().flat_map(|(_, mesh)| &mesh.shapes).collect();
        let named = of_sex(self.sex, shapes.iter().flat_map(|shape| named_in(shape)));

        let linked: BTreeSet<_> = bodies
            .iter()
            .filter_map(|(_, mesh)| Some(below("meshes", mesh.morphs.as_ref()?)))
            .collect();
        let engines = [OBODY, AUTOBODY, ENGINE];
        let changes = engines.iter().any(|dll| self.files.has(dll));
        if changes && bodies.iter().any(|(_, mesh)| mesh.morphs.is_none()) {
            let line = format!("{people}: the body cannot change its shape in the game");
            let sets = self.sets(project);
            if !sets.is_empty() && sets.iter().all(|set| !set.morphs) {
                let why = "Its maker turned that off. Install another body mod";
                self.report.wrong.push(format!("{line}. {why}"));
            } else {
                self.report.build.push(line);
            }
        }
        let mut by_morphs = None;
        for file in linked {
            if self.files.is_missing(&file) {
                self.report.build.push(format!(
                    "{people}: the body uses {file}, which is not there"
                ));
            } else if let Some(morphs) = self.read(&file, nif::read_morphs)? {
                let same = |shape: &&String| {
                    let mut names = morphs.iter().map(|(name, _)| name);
                    names.any(|name| name.eq_ignore_ascii_case(shape))
                };
                if !shapes.iter().any(same) {
                    self.report.build.push(format!(
                        "{people}: {} is for another body than {word}body",
                        short(&file)
                    ));
                }
                by_morphs = by_morphs.or(family_of_morphs(&morphs));
            }
        }

        let by_name = named.first().and_then(|body| family(body));
        if let (Some(name), Some(morphs)) = (by_name, by_morphs)
            && name != morphs
        {
            self.report.build.push(format!(
                "{people}: two bodies at once, since the mesh is for {name} and its morphs are for \
                 {morphs}"
            ));
        }
        let slides = of_sex(self.sex, installed(project, self.sex).into_iter());
        let (name, found) = match (&named[..], by_morphs, &slides[..]) {
            ([body, ..], ..) => (body.name.to_owned(), family(body)),
            ([], Some(family), _) => (family.to_owned(), Some(family)),
            ([], None, [body]) => (
                format!("{}, by the names in BodySlide", body.name),
                family(body),
            ),
            _ => ("not known which one".to_owned(), None),
        };
        self.report
            .bodies
            .push(format!("{people}: a body from a mod, {name}"));

        let families: BTreeSet<_> = slides.iter().filter_map(|body| family(body)).collect();
        if families.len() > 1 {
            self.report.look.push(format!(
                "{people}: BodySlide has the files of several bodies: {}. Only one can be used",
                join(&slides)
            ));
        } else if let Some(found) = found
            && !families.is_empty()
            && !families.contains(found)
        {
            self.report.look.push(format!(
                "{people}: BodySlide has the files for {}, but the body is {name}. Build the body \
                 and all clothing again",
                join(&slides)
            ));
        }
        Ok(found)
    }

    /// `named`: the user said which mod the skin is from.
    fn skin(&mut self, named: bool) {
        let word = self.word;
        let mut of_game = Vec::new();
        let mut of_mod = false;
        for part in ["body_1", "hands_1", "head"] {
            for map in ["", "_msn"] {
                let name = format!("{word}{part}{map}.dds");
                let file = format!("textures\\actors\\character\\{word}\\{name}");
                if self.files.place(&file).is_mod() {
                    of_mod = true;
                } else {
                    of_game.push(name);
                }
            }
        }
        if !of_mod {
            self.report.look.push(format!(
                "{}: the body is from a mod, the skin is that of the game. They may not fit",
                self.people
            ));
        } else if !of_game.is_empty() {
            self.report.look.push(format!(
                "{}: the skin is from a mod, but it has no {}. Those of the game may look different",
                self.people,
                of_game.join(", ")
            ));
        }
        if of_mod && !named {
            self.report.open.push(format!(
                "{}: for which body the skin is. Its files do not say it. Name its mod with --skin",
                self.people
            ));
        }
    }

    /// Presets and skins only say by their names which body they are for.
    fn names(&mut self, family: &str, project: &Project, skins: &[String]) {
        let people = self.people;
        let mut others = Vec::new();
        for preset in presets::of_obody(project) {
            if foreign(self.sex, bodies_of_preset(preset), family).is_some() {
                others.push(preset.name.as_str());
            }
        }
        if self.files.has(OBODY) && !others.is_empty() {
            let shown = others.len().min(5);
            let more = match others.len() - shown {
                0 => String::new(),
                more => format!(" and {more} more"),
            };
            self.report.look.push(format!(
                "{people}: OBody NG can give presets for another body, unless its settings exclude \
                 them: {}{more}",
                others[..shown].join(", ")
            ));
        }
        for skin in skins.iter().filter(|skin| !is_for_children(skin)) {
            if let Some(other) = foreign(self.sex, named_in(skin), family) {
                self.report.look.push(format!(
                    "{people}: the skin \"{skin}\" is for {other}, the body is {family}"
                ));
            }
        }
    }
}

/// Each body once, and only those for this sex.
fn of_sex(sex: Sex, bodies: impl Iterator<Item = &'static Body>) -> Vec<&'static Body> {
    let mut all: Vec<_> = bodies.filter(|body| body.sex == sex).collect();
    all.sort_by_key(|body| body.name);
    all.dedup();
    all
}

/// The bodies, if all of them are of another family.
pub fn foreign(sex: Sex, bodies: Vec<&'static Body>, own: &str) -> Option<String> {
    let bodies = of_sex(sex, bodies.into_iter());
    let other = |body: &&Body| family(body).is_some_and(|family| family != own);
    (!bodies.is_empty() && bodies.iter().all(other)).then(|| join(&bodies))
}

/// The game has no such bones, and neither has XPMSE 2.22, which adds many to it.
fn has_physics(bone: &str) -> bool {
    bone.starts_with("l breast0") || bone.starts_with("r breast0")
}

fn join(bodies: &[&Body]) -> String {
    let names: Vec<_> = bodies.iter().map(|body| body.name).collect();
    names.join(", ")
}

fn short(file: &str) -> &str {
    file.rsplit('\\').next().unwrap_or(file)
}
