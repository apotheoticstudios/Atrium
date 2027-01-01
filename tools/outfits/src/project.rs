//! What BodySlide finds in its folder: slider sets, their groups, presets and its own settings.
use crate::nif;
use crate::xml::{Tag, encode, tags};
use std::collections::hash_map::Entry;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{MAIN_SEPARATOR_STR, Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::UNIX_EPOCH;
use std::{fs, io, iter, thread};

/// Our own file. It is never read as a source, or an old build would decide about the next one.
const OWN_GROUPS: &str = "Atrium build.xml";
/// A folder in `SliderSets` with sets under another name, see `Renamed`.
const OWN_SETS: &str = "Atrium build";
const SKYRIM_SE: &str = "<TargetGame>4</TargetGame>";
const MARK: &str = "<!-- Written by Atrium for each build. Changes are lost. -->";
/// What the user ticked in BodySlide, and where it is while a build has a file of our own.
const TICKED: [&str; 2] = ["BuildSelection.xml", "BuildSelection.xml.before"];

#[derive(Clone, Debug, PartialEq)]
pub struct Set {
    pub name: String,
    /// The file that it comes from, without folder and extension.
    pub file: String,
    pub path: PathBuf,
    /// The mesh that it makes, without `_0.nif` or `.nif`, with backslashes.
    pub output: String,
    /// Two meshes, for a slim and a heavy body.
    pub weights: bool,
    /// BodySlide also makes a file with its morphs, which move it in the game.
    pub morphs: bool,
    pub groups: Vec<String>,
    /// Names inside of it that can tell the body: its reference, its shapes and their files.
    pub inside: Vec<String>,
    pub sliders: Vec<Slider>,
    /// It names files for its sliders, but none of them is there. BodySlide does not mind, and
    /// builds it with the same shape for everybody.
    pub stiff: bool,
    /// Changes when anything changes that BodySlide reads for it.
    pub print: u64,
    /// The file with its shapes, in the first of the folders.
    source: String,
    /// The folders in `ShapeData` with its shapes and sliders.
    pub folders: Vec<String>,
    /// The files with what its sliders do, in one of these folders.
    moves: Vec<String>,
    /// The set that it takes more sliders from.
    base: Option<String>,
    /// The parts that BodySlide can leave out, if the user ticks them there. Not those that it
    /// leaves out already.
    pub zaps: Vec<String>,
    /// Which of them this build leaves out.
    pub off: Vec<String>,
    /// Where it starts in its file.
    pub at: usize,
    /// Another set has its name too, so BodySlide gets it under this one.
    renamed: bool,
    /// Shapes whose light is made in another way.
    pub light: HashMap<String, Light>,
    /// A shape without anything left stays, but nobody sees it.
    pub keeps: bool,
    /// Only BodySlide knows how to make it.
    pub odd: bool,
    /// It has no files for BodySlide, but it was made for the body.
    pub fit: Option<Fit>,
    /// It was made for another body.
    pub via: Option<Via>,
}

/// The way from the body that an outfit was made for to another one, see `via.rs`.
#[derive(Clone, Debug, PartialEq)]
pub struct Via {
    pub from: &'static str,
    /// These sliders give it the shape that both bodies have. Gloves and boots can be without any: the
    /// arms and legs of all these bodies are much the same.
    pub sliders: &'static [&'static str],
    /// How it goes along with the other body. Its meshes are only there while it is built. `None` if
    /// that body is not built.
    pub fit: Option<Fit>,
}

/// Finished clothes that go along with a body, see `fit.rs`.
#[derive(Clone, Debug, PartialEq)]
pub struct Fit {
    /// The files of their mod, for a slim and for a heavy body, or twice the archive with both.
    pub meshes: [PathBuf; 2],
    /// What is in them, if these are no files of their own.
    pub ready: Option<Arc<[Vec<u8>; 2]>>,
    /// Which of its shapes the body has in each of them.
    pub worn: [usize; 2],
    pub body: Arc<Set>,
    /// These give the body its other shapes.
    pub presets: Arc<Vec<Preset>>,
    /// Changes with the body and its shapes.
    pub print: u64,
    /// The shape with the skin of this body, in the place of another one.
    pub skin: Option<String>,
}

impl Fit {
    /// The archive that has both files.
    pub fn archive(&self) -> Option<&Path> {
        let [file, _] = &self.meshes;
        let is_archive = file
            .extension()
            .is_some_and(|end| end.eq_ignore_ascii_case("bsa"));
        is_archive.then_some(file)
    }
}

/// How the light of a shape is made.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Light {
    /// It stays as its maker made it.
    pub locked: bool,
    /// The seams of the texture cannot be seen.
    pub smooth: bool,
}

impl Default for Light {
    fn default() -> Self {
        Self {
            locked: false,
            smooth: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Slider {
    pub name: String,
    /// Where it stands if no preset moves it, for a slim and for a heavy body.
    pub start: [f32; 2],
    /// It moves the shape. Others leave a part out, for example, or count backwards.
    pub shapes: bool,
    /// Whether the user left this part out in BodySlide, or wanted it.
    pub ticked: Option<bool>,
}

/// What BodySlide's log says before the name of a file that it could not write.
pub const NO_MORPHS: &str = "Failed to create TRI file to '";

impl Set {
    /// Clothes with the sliders of the body that they were made for.
    pub fn fitted(project: &Project, mesh: &str, fit: Fit, print: u64) -> Self {
        let morphs = project.of_mod(&format!("{mesh}.tri"));
        let body = &*fit.body;
        let worn = fit.worn.map(|own| own.to_string());
        Self {
            // No other set has a name like this.
            name: mesh.split_once('\\').map_or(mesh, |(_, own)| own).into(),
            file: String::new(),
            path: match fit.archive() {
                Some(archive) => archive.into(),
                None => project.in_data(&format!("{mesh}_1.nif")),
            },
            output: mesh.into(),
            weights: true,
            // Their mod can have another kind of file with this name.
            morphs: body.morphs && !morphs.is_some_and(|file| file.exists()),
            groups: Vec::new(),
            inside: Vec::new(),
            sliders: body
                .sliders
                .iter()
                .filter(|own| own.shapes)
                .cloned()
                .collect(),
            stiff: false,
            print: mix(fit.print, &[&print.to_string(), &worn[0], &worn[1]]),
            source: String::new(),
            folders: Vec::new(),
            moves: Vec::new(),
            base: None,
            zaps: Vec::new(),
            off: Vec::new(),
            at: 0,
            renamed: false,
            light: HashMap::new(),
            keeps: false,
            odd: false,
            fit: Some(fit),
            via: None,
        }
    }

    /// Windows does not care about upper and lower case, and neither does BodySlide.
    pub fn key(&self) -> String {
        self.output.to_lowercase()
    }

    pub fn meshes(&self) -> Vec<String> {
        let ends: &[&str] = if self.weights {
            &["_0.nif", "_1.nif"]
        } else {
            &[".nif"]
        };
        ends.iter().map(|end| self.output.clone() + end).collect()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Preset {
    pub name: String,
    pub file: PathBuf,
    pub set: String,
    pub groups: Vec<String>,
    /// Changes with its sliders.
    pub print: u64,
    /// Without sliders, so it leaves all as it was made. BodySlide only saves what is different from
    /// that, so most presets without a shape are empty.
    pub plain: bool,
}

impl Preset {
    /// One of our own, for whoever has none. There is no file with this name.
    pub fn plain() -> Self {
        Self {
            name: "Plain body".into(),
            file: PathBuf::new(),
            set: String::new(),
            groups: Vec::new(),
            print: 0,
            plain: true,
        }
    }
}

/// A mod with files for BodySlide.
#[derive(Clone, Debug, PartialEq)]
pub struct Mod {
    /// A later one wins over those before it.
    pub place: usize,
    pub name: String,
}

#[derive(Debug, Default)]
pub struct Project {
    pub folder: PathBuf,
    pub sets: Vec<Set>,
    pub presets: Vec<Preset>,
    /// Names that several sets have. BodySlide only sees the first of them, and these cannot get
    /// another one.
    pub twice: Vec<String>,
    /// Sets that cannot be named in a group file, because their file is not UTF-8, and those that
    /// would write outside of the output folder. Also whole files that lack their end.
    pub unreadable: Vec<String>,
    /// Sets that get more sliders from an add-on.
    pub extended: Vec<String>,
    /// What the user chose in BodySlide for a mesh with several sets.
    pub chosen: HashMap<String, String>,
    pub last_preset: Option<String>,
    /// For meshes of the last build that are in the Data folder: the file of the mod below each of
    /// them, or nothing. By the mesh in small letters.
    pub beneath: HashMap<String, Option<PathBuf>>,
    /// The mod of each file for BodySlide, by its path in the Data folder in small letters with `/`.
    pub mods: HashMap<String, Mod>,
    /// Files in the Data folder that can be clothes. If there are none, a search finds them.
    pub meshes: Vec<String>,
    /// Those that are only in an archive, and in which one. In small letters, as a set names them.
    pub packed: HashMap<String, PathBuf>,
    /// The same for all that the game itself has, also if a mod has something else there.
    pub of_game: HashMap<String, PathBuf>,
    /// `beneath` is complete. Without that, a mesh in the Data folder can be from the last build.
    pub knows_meshes: bool,
    /// FSMP is there, which moves cloth and hair.
    pub physics: bool,
}

/// Where BodySlide is seen for the time of a build, if its own path has letters that it cannot read.
/// Not among the temporary files, since those can have the name of the user in their path.
pub fn plain_link() -> Option<String> {
    let folder = std::env::var("ProgramData").ok()?;
    Some(format!("{folder}\\Atrium BodySlide"))
}

impl Project {
    pub fn read(folder: &Path) -> io::Result<Self> {
        let mut project = Self {
            folder: folder.to_owned(),
            ..Self::default()
        };
        let mut groups: HashMap<String, Vec<String>> = HashMap::new();
        for file in files(&folder.join("SliderGroups"), "xml")? {
            if file
                .file_name()
                .is_some_and(|n| n.eq_ignore_ascii_case(OWN_GROUPS))
            {
                continue;
            }
            let mut group = String::new();
            for tag in tags(&text(&file)?).filter(|t| !t.end) {
                match tag.name {
                    "Group" => group = tag.attribute("name").unwrap_or_default(),
                    "Member" => {
                        let member = tag.attribute("name").unwrap_or_default();
                        groups.entry(member).or_default().push(group.clone());
                    }
                    _ => (),
                }
            }
        }
        let (mut zaps, mut ticked) = (HashMap::new(), HashMap::new());
        for tag in tags(&selection(folder)?) {
            match tag.name {
                "OutputChoice" => {
                    if let (Some(path), Some(choice)) =
                        (tag.attribute("path"), tag.attribute("choice"))
                    {
                        let path = output(&path, "").to_lowercase();
                        project.chosen.insert(path, choice);
                    }
                }
                "ZapChoice" => {
                    let about = |what| tag.attribute(what).unwrap_or_default();
                    let is_on = matches!(&*about("choice").to_lowercase(), "true" | "1");
                    ticked.insert((about("project"), about("zap")), is_on);
                    let print = zaps.entry(about("project")).or_default();
                    *print = mix(*print, &tag.raw());
                }
                _ => (),
            }
        }
        project.read_sets(&groups, &zaps)?;
        for set in &mut project.sets {
            let is_off = |zap: &String| ticked.get(&(set.name.clone(), zap.clone())) == Some(&true);
            set.zaps.retain(|zap| !is_off(zap));
            for own in &mut set.sliders {
                own.ticked = ticked.get(&(set.name.clone(), own.name.clone())).copied();
            }
        }
        let all = files(&folder.join("SliderPresets"), "xml")?;
        for presets in in_parallel(&all, |file| presets_in(file)) {
            project.presets.extend(presets?);
        }
        project.last_preset = tags(&text(&folder.join("BodySlide.xml"))?)
            .find(|t| t.name == "SelectedPreset" && !t.end)
            .map(|t| t.text())
            .filter(|name| !name.is_empty());
        Ok(project)
    }

    fn read_sets(
        &mut self,
        groups: &HashMap<String, Vec<String>>,
        zaps: &HashMap<String, u64>,
    ) -> io::Result<()> {
        let folder = self.folder.join("SliderSets");
        let mut names = HashMap::new();
        let (mut add_ons, mut others) = (Vec::new(), Vec::new());
        let mut all = [files(&folder, "osp")?, files(&folder, "xml")?].concat();
        // Left from a build that was stopped.
        all.retain(|file| !file.starts_with(folder.join(OWN_SETS)));
        for (file, sets) in all.iter().zip(in_parallel(&all, |file| sets_in(file))) {
            let Some(sets) = sets? else {
                let name = file.file_name().unwrap_or_default();
                self.unreadable.push(name.to_string_lossy().into_owned());
                continue;
            };
            for (mut set, is_add_on) in sets {
                if set.name.contains('\u{fffd}') || !stays_inside(&set.output) {
                    self.unreadable.push(set.name);
                    continue;
                }
                match names.entry(set.name.to_lowercase()) {
                    Entry::Vacant(new) => new.insert(set.print),
                    Entry::Occupied(first) => {
                        // Often it is the same file twice, from two versions of a mod.
                        if *first.get() != set.print {
                            others.push((set, is_add_on));
                        }
                        continue;
                    }
                };
                set.groups = groups.get(&set.name).cloned().unwrap_or_default();
                set.print = mix(set.print, &[&format!("{:?}", zaps.get(&set.name))]);
                if is_add_on {
                    add_ons.push(set);
                } else {
                    self.sets.push(set);
                }
            }
        }
        let mut read = HashMap::new();
        for (mut set, is_add_on) in others {
            // Whatever names an add-on means the first one.
            if is_add_on || alone(&set, &mut read)?.is_none() {
                self.twice.push(set.name);
                continue;
            }
            set.groups = groups.get(&set.name).cloned().unwrap_or_default();
            let mut new = (2..).map(|n| format!("{} ({n})", set.name));
            set.name = new
                .find(|name| !names.contains_key(&name.to_lowercase()))
                .unwrap_or_default();
            names.insert(set.name.to_lowercase(), set.print);
            set.renamed = true;
            self.sets.push(set);
        }
        self.add_sources(&mut add_ons)?;
        // BodySlide builds an add-on together with its set if both make the same mesh.
        for set in add_ons {
            let with_base = |s: &Set| Some(&s.name) == set.base.as_ref() && s.key() == set.key();
            match self.sets.iter().find(|s| with_base(s)) {
                Some(base) => self.extended.push(base.name.clone()),
                None => self.sets.push(set),
            }
        }
        Ok(())
    }

    /// Adds to the print of each set the other things that BodySlide reads for it.
    fn add_sources(&mut self, add_ons: &mut [Set]) -> io::Result<()> {
        let shapes = self.folder.join("ShapeData");
        let all = self.sets.iter().chain(&*add_ons).flat_map(|s| &s.folders);
        // In their order, so that a fault always names the same one.
        let all: BTreeSet<_> = all.filter(|f| !f.is_empty()).map(|f| local(f)).collect();
        let all: Vec<_> = all.into_iter().collect();
        let known = in_parallel(&all, |folder| content(&shapes.join(folder)));
        let known: io::Result<HashMap<_, _>> = iter::zip(&all, known)
            .map(|(folder, own)| Ok((folder, own?)))
            .collect();
        let known = known?;
        for set in self.sets.iter_mut().chain(&mut *add_ons) {
            for folder in set.folders.iter().filter(|f| !f.is_empty()) {
                set.print = mix(set.print, &[&known[&local(folder)]]);
            }
            let folders = set.folders.iter().filter(|f| !f.is_empty());
            let folders: Vec<_> = folders.map(|f| shapes.join(local(f))).collect();
            let there = |file: &String| folders.iter().any(|f| f.join(local(file)).is_file());
            // With a base it has the sliders of that too.
            set.stiff = set.base.is_none() && !set.moves.is_empty() && !set.moves.iter().any(there);
        }
        // An add-on also changes the clothing for its body, so a new one counts for all sets.
        let every = add_ons
            .iter()
            .fold(0, |all, s| mix(all, &[&s.print.to_string()]));
        let all = self.sets.iter().chain(&*add_ons);
        let own: HashMap<_, _> = all
            .map(|s| (s.name.clone(), (s.print, s.base.clone())))
            .collect();
        for set in self.sets.iter_mut().chain(add_ons) {
            let mut base = set.base.as_ref();
            // BodySlide does not follow them deeper either.
            for _ in 0..8 {
                let Some((print, next)) = base.and_then(|name| own.get(name)) else {
                    break;
                };
                set.print = mix(set.print, &[&print.to_string()]);
                base = next.as_ref();
            }
            set.print = mix(set.print, &[&every.to_string()]);
        }
        Ok(())
    }

    /// The mod that a file is from, if that is known.
    pub fn owner(&self, file: &Path) -> Option<&Mod> {
        let inside = file.strip_prefix(self.folder.parent()?.parent()?).ok()?;
        self.owner_of(&inside.to_string_lossy())
    }

    /// The same by the path in the Data folder.
    pub fn owner_of(&self, file: &str) -> Option<&Mod> {
        self.mods.get(&file.replace('\\', "/").to_lowercase())
    }

    /// The mod of finished clothes.
    pub fn owner_of_mesh(&self, mesh: &str) -> Option<&Mod> {
        match self.packed.get(mesh) {
            Some(archive) => self.owner(archive),
            None => self.owner_of(&format!("{mesh}_1.nif")),
        }
    }

    fn in_data(&self, file: &str) -> PathBuf {
        let data = self.folder.parent().and_then(Path::parent);
        data.unwrap_or(&self.folder).join(local(file))
    }

    /// The mesh that BodySlide starts from.
    pub fn shapes(&self, set: &Set) -> Option<PathBuf> {
        if let Some(fit) = &set.fit {
            return Some(fit.meshes[1].clone());
        }
        let folder = self
            .folder
            .join("ShapeData")
            .join(local(set.folders.first()?));
        (!set.source.is_empty()).then(|| folder.join(local(&set.source)))
    }

    /// The files with what the sliders of this set do.
    pub fn moves(&self, set: &Set) -> BTreeSet<PathBuf> {
        let files = set.moves.iter();
        let files = files.filter_map(|file| self.beside(&set.folders, file));
        files.map(|(_, path)| path).collect()
    }

    /// What is in there. `None` if it is not there.
    pub fn source(&self, set: &Set) -> io::Result<Option<Vec<u8>>> {
        if let Some(ready) = set.fit.as_ref().and_then(|fit| fit.ready.as_ref()) {
            return Ok(Some(ready[1].clone()));
        }
        let file = self.shapes(set).filter(|file| file.is_file());
        file.map(fs::read).transpose()
    }

    /// The same by its path in Data. Only if it is there.
    pub fn starts_from(&self, set: &Set) -> Option<String> {
        if set.fit.as_ref().and_then(Fit::archive).is_some() {
            // Who draws it finds it in there.
            return set.meshes().pop();
        }
        let file = self.shapes(set).filter(|file| file.is_file())?;
        let file = file.strip_prefix(&self.folder).ok()?;
        let file = file.to_string_lossy().replace('/', "\\");
        Some(format!("CalienteTools\\BodySlide\\{file}"))
    }

    /// Whether Data has a mesh that this set makes, from its mod or from the last build.
    pub fn has_mesh(&self, set: &Set) -> bool {
        let data = self.folder.parent().and_then(Path::parent);
        let mut meshes = set.meshes().into_iter();
        data.is_some_and(|data| meshes.any(|mesh| data.join(local(&mesh)).is_file()))
    }

    /// A file with sliders in the first of these folders in `ShapeData` that has it, and its path from
    /// there.
    pub fn beside(&self, folders: &[String], file: &str) -> Option<(String, PathBuf)> {
        let shapes = self.folder.join("ShapeData");
        let folders = folders.iter().filter(|folder| !folder.is_empty());
        let mut files = folders.map(|folder| {
            let file = format!("{folder}\\{file}").replace('/', "\\");
            let path = shapes.join(local(&file));
            (file, path)
        });
        files.find(|(_, path)| path.is_file())
    }

    /// Whether what it makes only moves with FSMP.
    pub fn needs_physics(&self, set: &Set) -> bool {
        let names = self.shapes(set).and_then(|file| nif::names(&file));
        names.is_some_and(|all| nif::moves(&all))
    }

    /// The file of a mod for this mesh, whether or not one of ours lies over it.
    pub fn of_mod(&self, mesh: &str) -> Option<PathBuf> {
        match self.beneath.get(&mesh.to_lowercase()) {
            Some(file) => file.clone(),
            None => Some(self.in_data(mesh)),
        }
    }

    /// The set that made the mesh in the Data folder, if one is clearly the closest. So whoever
    /// installed a body with underwear, or clothing with physics, gets the same again.
    pub fn installed<'a>(&self, sets: &[&'a Set]) -> Option<&'a Set> {
        let mut meshes = sets.iter().flat_map(|s| s.meshes());
        let mesh = meshes.find_map(|m| nif::names(&self.of_mod(&m)?))?;
        let mut all = Vec::new();
        for set in sets {
            // One without its shapes cannot be built anyway.
            let names = self.shapes(set).and_then(|file| nif::names(&file));
            all.extend(names.map(|own| (own.symmetric_difference(&mesh).count(), *set)));
        }
        all.sort_by_key(|(different, _)| *different);
        let (best, set) = *all.first()?;
        // More than half of the names: that is a mesh from somewhere else.
        let clear = all.get(1).is_none_or(|(next, _)| best < *next) && best * 2 <= mesh.len();
        clear.then_some(set)
    }

    /// The meshes in the Data folder that somebody can wear, as a set names them.
    pub fn worn(&self) -> io::Result<Vec<String>> {
        let data = self.folder.parent().and_then(Path::parent);
        let mut all = Vec::new();
        if self.meshes.is_empty()
            && let Some(data) = data
        {
            worn(&data.join("meshes"), "meshes", &mut |mesh| all.push(mesh))?;
        }
        let known = self.meshes.iter().filter_map(|mesh| worn_name(mesh));
        all.extend(known.map(str::to_owned));
        all.retain(|mesh| !self.packed.contains_key(&mesh.to_lowercase()));
        all.extend(self.packed.keys().cloned());
        all.sort();
        Ok(all)
    }

    /// What BodySlide's log says about sets that it could not build, the last word on each.
    pub fn faults(&self) -> io::Result<HashMap<String, String>> {
        let mut log = text(&self.folder.join("Log_BS.txt"))?;
        if let Some(link) = plain_link() {
            // It is gone after the build.
            log = log.replace(&link, &self.folder.to_string_lossy());
        }
        let (mut faults, mut morphs) = (HashMap::new(), HashMap::new());
        for line in log.lines() {
            if let Some((_, fault)) = line.split_once("Failed to build '")
                && let Some((set, why)) = fault.split_once("': ")
            {
                faults.insert(set.to_owned(), why.trim().to_owned());
            }
            // Here it names the file and not the set.
            if let Some(at) = line.find(NO_MORPHS)
                && let Some((file, _)) = line[at + NO_MORPHS.len()..].rsplit_once(".tri'")
            {
                let key = file.replace('/', "\\").to_lowercase();
                morphs.insert(key, line[at..].trim().to_owned());
            }
        }
        for set in self.sets.iter().filter(|_| !morphs.is_empty()) {
            if let Some(said) = morphs.get(&set.key()) {
                faults.entry(set.name.clone()).or_insert(said.clone());
            }
        }
        Ok(faults)
    }

    /// At its first start BodySlide asks for the game in a window, even with `-q`. This answers it
    /// for the time of a build. Then the file is back as it was, since that window sets up more.
    pub fn with_game<T>(&self, build: impl FnOnce() -> io::Result<T>) -> io::Result<T> {
        let file = self.folder.join("Config.xml");
        // Moved and not changed: it can be the same file as one in Atrium's library.
        let kept = self.folder.join("Config.xml.atrium");
        if kept.exists() {
            // The last build was stopped.
            fs::rename(&kept, &file)?;
        }
        let old = text(&file)?;
        let mut new = old.replace("<TargetGame>-1</TargetGame>", "");
        // It would read the sets of another folder than the one that was read here.
        if let Some((start, rest)) = new.split_once("<ProjectPath>")
            && let Some((path, rest)) = rest.split_once("</ProjectPath>")
            && !path.trim().is_empty()
        {
            new = format!("{start}{rest}");
        }
        if !tags(&new).any(|t| t.name == "TargetGame" && !t.end) {
            new = match new.split_once("<Config>") {
                Some((start, rest)) => format!("{start}<Config>{SKYRIM_SE}{rest}"),
                None => format!("<Config>{SKYRIM_SE}</Config>"),
            };
        }
        if new == old {
            return build();
        }
        if file.exists() {
            fs::rename(&file, &kept)?;
        }
        fs::write(&file, new)?;
        let built = build();
        if kept.exists() {
            fs::rename(&kept, &file)?;
        } else {
            fs::remove_file(&file)?;
        }
        built
    }

    /// BodySlide writes into these, and they can be the same files as some in Atrium's library. So it
    /// gets copies.
    pub fn own_files(&self) -> io::Result<()> {
        for name in ["BodySlide.xml", "BuildSelection.xml", "Log_BS.txt"] {
            let file = self.folder.join(name);
            // Nobody can write into one that is write-protected.
            if fs::metadata(&file).is_ok_and(|about| !about.permissions().readonly()) {
                let copy = self.folder.join(format!("{name}.atrium"));
                fs::copy(&file, &copy)?;
                fs::rename(copy, file)?;
            }
        }
        Ok(())
    }

    /// BodySlide only reads the first of several sets with one name. So for the time of a build, the
    /// others are in files of our own, each under the name that it has here.
    pub fn rename<'a>(&self, sets: impl Iterator<Item = &'a Set>) -> io::Result<Renamed> {
        let renamed = Renamed(self.folder.join("SliderSets").join(OWN_SETS));
        // Left from a build that was stopped.
        renamed.delete()?;
        let mut read = HashMap::new();
        for (at, set) in sets.filter(|set| set.renamed).enumerate() {
            let Some(xml) = alone(set, &mut read)? else {
                continue;
            };
            fs::create_dir_all(&renamed.0)?;
            fs::write(renamed.0.join(format!("{at}.osp")), xml)?;
        }
        Ok(renamed)
    }

    /// BodySlide reads from one file which parts it leaves out. For the time of a build, ours has what
    /// the user ticked there, and what they chose in Atrium.
    pub fn take_off<'a>(&self, sets: impl Iterator<Item = &'a Set>) -> io::Result<TakenOff> {
        let taken = TakenOff(TICKED.map(|name| self.folder.join(name)));
        // Left from a build that was stopped.
        taken.put_back()?;
        let mut lines = String::new();
        for set in sets {
            let name = encode(&set.name);
            for zap in set.off.iter().map(|zap| encode(zap)) {
                lines +=
                    &format!("    <ZapChoice project=\"{name}\" zap=\"{zap}\" choice=\"true\"/>\n");
            }
        }
        if lines.is_empty() {
            return Ok(taken);
        }
        let [file, kept] = &taken.0;
        const END: &str = "</BuildSelection>";
        let old = text(file)?;
        // The last word on a part counts.
        let new = match old.rsplit_once(END) {
            Some((start, end)) => format!("{start}{MARK}\n{lines}{END}{end}"),
            None => format!("<BuildSelection>\n{MARK}\n{lines}{END}\n"),
        };
        // Moved and not changed: it can be the same file as one in Atrium's library.
        if file.exists() {
            fs::rename(file, kept)?;
        }
        fs::write(file, new)?;
        Ok(taken)
    }

    /// Lets `build` start BodySlide with the shape of a preset, by the file and the name in it. A
    /// file of our own, because BodySlide builds another shape and says nothing if it cannot find
    /// the preset: it cuts the spaces off its name, and is stricter with old and damaged files.
    /// The sliders in `starts` that the preset does not have start there in every set.
    pub fn with_preset<T>(
        &self,
        preset: &Preset,
        starts: &[Slider],
        build: impl FnOnce(&Path, &str) -> io::Result<T>,
    ) -> io::Result<T> {
        const NAME: &str = "Atrium build";
        let file = self.folder.join("Atrium preset.xml");
        let gone = || match fs::remove_file(&file) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
        // Left from a build that was stopped. It can be the same file as one in Atrium's library.
        gone()?;
        let (mut sliders, mut inside) = (String::new(), false);
        let mut known = HashSet::new();
        let line = |name: &str, size: &str, value: &str| {
            format!("    <SetSlider name=\"{name}\" size=\"{size}\" value=\"{value}\"/>\n")
        };
        for tag in tags(&text(&preset.file)?).filter(|t| !t.end) {
            let about = |what| encode(&tag.attribute(what).unwrap_or_default());
            if tag.name == "Preset" {
                // If two have this name, BodySlide only sees the first.
                if inside {
                    break;
                }
                inside = tag.attribute("name").as_ref() == Some(&preset.name);
            } else if inside && tag.name == "SetSlider" {
                let [name, size, value] = ["name", "size", "value"].map(about);
                sliders += &line(&name, &size, &value);
                known.insert((name, size));
            }
        }
        for slider in starts {
            let name = encode(&slider.name);
            for (size, value) in ["small", "big"].into_iter().zip(slider.start) {
                let has = |size: &str| known.contains(&(name.clone(), size.into()));
                if !has(size) && !has("both") {
                    sliders += &line(&name, size, &value.to_string());
                }
            }
        }
        let xml = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n{MARK}\n<SliderPresets>\n  \
             <Preset name=\"{NAME}\">\n{sliders}  </Preset>\n</SliderPresets>\n"
        );
        fs::write(&file, xml)?;
        let built = build(&file, NAME);
        gone()?;
        built
    }

    /// Writes one group for each build. Then BodySlide has one set for each mesh and asks nothing.
    pub fn write_groups<'a>(
        &self,
        groups: impl Iterator<Item = (String, &'a [&'a Set])>,
    ) -> io::Result<()> {
        let folder = self.folder.join("SliderGroups");
        let file = folder.join(OWN_GROUPS);
        let old = text(&file)?;
        // If the computer went off in between, it can be empty or only have zeros.
        let is_empty = old.trim_matches(['\0', ' ', '\r', '\n']).is_empty();
        if !is_empty && !old.contains(MARK) {
            let message = format!(
                "{} is not from Atrium. It was not changed. Give it another name, then build again.",
                file.display()
            );
            return Err(io::Error::new(io::ErrorKind::AlreadyExists, message));
        }
        let mut xml =
            format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n{MARK}\n<SliderGroups>\n");
        for (name, sets) in groups {
            xml += &format!("  <Group name=\"{}\">\n", encode(&name));
            for set in sets {
                xml += &format!("    <Member name=\"{}\"/>\n", encode(&set.name));
            }
            xml += "  </Group>\n";
        }
        fs::create_dir_all(&folder)?;
        // A new file, since the old one can be the same as one in Atrium's library.
        if file.exists() {
            fs::remove_file(&file)?;
        }
        fs::write(file, xml + "</SliderGroups>\n")
    }
}

/// What the user ticked in BodySlide, also if our own file is still there after a build that was
/// stopped.
fn selection(folder: &Path) -> io::Result<String> {
    let [file, kept] = TICKED.map(|name| folder.join(name));
    let ticked = text(if kept.exists() { &kept } else { &file })?;
    Ok(Some(ticked)
        .filter(|all| !all.contains(MARK))
        .unwrap_or_default())
}

/// After the build, the file of the user is back.
pub struct TakenOff([PathBuf; 2]);

impl TakenOff {
    fn put_back(&self) -> io::Result<()> {
        let [file, kept] = &self.0;
        if kept.exists() {
            fs::rename(kept, file)
        } else if text(file)?.contains(MARK) {
            // There was none before.
            fs::remove_file(file)
        } else {
            Ok(())
        }
    }
}

impl Drop for TakenOff {
    fn drop(&mut self) {
        let _ = self.put_back();
    }
}

/// They are gone after the build.
pub struct Renamed(PathBuf);

impl Renamed {
    fn delete(&self) -> io::Result<()> {
        match fs::remove_dir_all(&self.0) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }
}

impl Drop for Renamed {
    fn drop(&mut self) {
        let _ = self.delete();
    }
}

/// A file with only this set, under its name of now. `None` if its letters are not UTF-8, or if
/// BodySlide does not read its file at all. `read` has the files of before, as many can be in one.
fn alone(set: &Set, read: &mut HashMap<PathBuf, String>) -> io::Result<Option<String>> {
    let all = match read.entry(set.path.clone()) {
        Entry::Vacant(new) => new.insert(text(&set.path)?),
        Entry::Occupied(old) => old.into_mut(),
    };
    // It says how the rest is written.
    let head = tags(all).find(|tag| tag.name == "SliderSetInfo" && !tag.end);
    let from = all.get(set.at..).unwrap_or_default();
    let mut tags = tags(from);
    let (Some(head), Some(start)) = (head, tags.next()) else {
        return Ok(None);
    };
    let Some(end) = tags.find(|tag| tag.end && tag.name == start.name) else {
        return Ok(None);
    };
    let (kind, inside) = (start.name, &from[start.whole.len()..end.at]);
    let whole = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n{MARK}\n{}\n<{kind} name=\"{}\">{inside}</{kind}>\n</SliderSetInfo>\n",
        head.whole,
        encode(&set.name)
    );
    Ok(Some(whole).filter(|whole| !whole.contains('\u{fffd}')))
}

/// BodySlide's files have the separators of Windows, or both.
pub fn local(path: &str) -> String {
    path.replace(['\\', '/'], MAIN_SEPARATOR_STR)
}

/// Whether a mesh stays in the output folder, wherever that is, and has a name that Windows allows.
pub fn stays_inside(output: &str) -> bool {
    let is_wrong = |c: char| c.is_control() || "<>:\"|?*".contains(c);
    !output
        .split('\\')
        .any(|part| part == ".." || part.contains(is_wrong))
}

/// Also for NPC looks.
pub fn presets_in(file: &Path) -> io::Result<Vec<Preset>> {
    let mut all: Vec<Preset> = Vec::new();
    for tag in tags(&text(file)?).filter(|t| !t.end) {
        if let Some(preset) = all.last_mut().filter(|_| tag.name != "Preset") {
            preset.print = mix(preset.print, &tag.raw());
        }
        match (tag.name, all.last_mut()) {
            ("Preset", _) => all.push(Preset {
                name: tag.attribute("name").unwrap_or_default(),
                file: file.to_owned(),
                set: tag.attribute("set").unwrap_or_default(),
                groups: Vec::new(),
                print: 0,
                plain: true,
            }),
            ("Group", Some(preset)) => preset.groups.extend(tag.attribute("name")),
            ("SetSlider", Some(preset)) => preset.plain = false,
            _ => (),
        }
    }
    Ok(all)
}

/// How BodySlide reads these words of a slider.
pub fn is(tag: &Tag, what: &str) -> bool {
    let value = tag.attribute(what).unwrap_or_default();
    let start = value.get(..4);
    start.is_some_and(|own| own.eq_ignore_ascii_case("true"))
}

/// The same for a set and its shapes, where another word means nothing.
fn is_set(tag: &Tag, what: &str, usual: bool) -> bool {
    match tag.attribute(what).as_deref() {
        Some("true" | "True" | "TRUE") => true,
        Some("false" | "False" | "FALSE") => false,
        own => own
            .and_then(|own| own.parse().ok())
            .map_or(usual, |own: i32| own != 0),
    }
}

/// The sets in one file, and whether each one only adds something to another set.
/// Nothing if the end of the file is missing. BodySlide does not read such a file either.
fn sets_in(file: &Path) -> io::Result<Option<Vec<(Set, bool)>>> {
    let text = text(file)?;
    let has_sets = text.contains("<SliderSet ");
    let needs = ["<SliderSetInfo", "</SliderSetInfo"][usize::from(has_sets)];
    // Other files can be there too, but these are always for outfits.
    if file
        .extension()
        .is_some_and(|end| end.eq_ignore_ascii_case("osp"))
        && !text.contains(needs)
    {
        return Ok(None);
    }
    let mut all = Vec::new();
    let stem = file
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let (mut set, mut folder) = (None::<Set>, String::new());
    // The first versions of BodySlide had other names for the same.
    let mut is_old = true;
    for tag in tags(&text) {
        if let Some(set) = set.as_mut().filter(|_| !tag.end) {
            set.print = mix(set.print, &tag.raw());
        }
        match (tag.name, tag.end) {
            ("SliderSetInfo", false) => {
                let version = tag.attribute("version").unwrap_or_default();
                is_old = !version.parse().is_ok_and(|version: u32| version > 0);
            }
            ("SliderSet" | "SliderSetAddOn", false) => {
                folder = String::new();
                set = Some(Set {
                    name: tag.attribute("name").unwrap_or_default(),
                    file: stem.clone(),
                    path: file.to_owned(),
                    output: String::new(),
                    weights: true,
                    morphs: true,
                    groups: Vec::new(),
                    inside: Vec::new(),
                    sliders: Vec::new(),
                    stiff: false,
                    print: 0,
                    source: String::new(),
                    folders: Vec::new(),
                    moves: Vec::new(),
                    base: None,
                    zaps: Vec::new(),
                    off: Vec::new(),
                    at: tag.at,
                    renamed: false,
                    light: HashMap::new(),
                    keeps: false,
                    odd: is_old || tag.name != "SliderSet",
                    fit: None,
                    via: None,
                });
            }
            ("OutputPath", false) => folder = tag.text(),
            ("BaseProject", false) => {
                if let Some(set) = set.as_mut().filter(|s| s.base.is_none()) {
                    set.base = tag.attribute("ProjectName");
                    set.odd = true;
                }
            }
            ("SliderDataFile" | "RemovedSlider", false) => {
                if let Some(set) = &mut set {
                    set.odd = true;
                }
            }
            ("ReferenceInfo", false) => {
                if let Some(set) = &mut set {
                    set.inside.extend(tag.attribute("ProjectName"));
                }
            }
            ("DataFolder" | "SetFolder", false) => {
                if let Some(set) = &mut set {
                    set.inside.push(tag.text());
                    set.folders.insert(0, tag.text());
                }
            }
            ("Shape" | "BaseShapeName", false) => {
                if let Some(set) = &mut set {
                    set.inside.push(tag.text());
                    set.inside.extend(tag.attribute("target"));
                    let more = tag.attribute("DataFolder").unwrap_or_default();
                    set.folders.extend(more.split(';').map(str::to_owned));
                    let light = Light {
                        locked: is_set(&tag, "LockNormals", false),
                        smooth: is_set(&tag, "SmoothSeamNormals", true),
                    };
                    set.light.insert(tag.text(), light);
                }
            }
            ("SourceFile", false) => {
                if let Some(set) = &mut set {
                    set.inside.push(tag.text());
                    set.source = tag.text();
                }
            }
            ("OutputFile", false) => {
                if let Some(set) = &mut set {
                    set.output = tag.text();
                    set.weights = is_set(&tag, "GenWeights", true);
                    set.morphs = !is_set(&tag, "PreventMorphFile", false);
                    set.keeps = is_set(&tag, "KeepZappedShapes", false);
                }
            }
            // A file for one slider, or one for all of them with the slider behind it.
            ("Data", false) => {
                if let Some(set) = &mut set {
                    let file = tag.text().replace('/', "\\");
                    let one = file.to_lowercase().ends_with(".bsd");
                    let all = file.rsplit_once('\\').map(|(file, _)| file.to_owned());
                    let file = if one { Some(file) } else { all };
                    set.moves.extend(file.filter(|f| !set.moves.contains(f)));
                }
            }
            ("Slider", false) => {
                if let Some(set) = &mut set {
                    let is = |what| is(&tag, what);
                    // Without a mesh for each weight there is only one value.
                    let values = if set.weights {
                        ["small", "big"]
                    } else {
                        ["default"; 2]
                    };
                    let start = |what| tag.attribute(what)?.trim().parse().ok();
                    let others = tag.attribute("zaptoggles").unwrap_or_default();
                    set.odd |= is("clamp") || is("toggle") || is("zap") && is("uv");
                    set.odd |= !others.is_empty();
                    let other = ["invert", "zap", "uv", "clamp", "hidden", "toggle"];
                    let slider = Slider {
                        name: tag.attribute("name").unwrap_or_default(),
                        start: values.map(|what| start(what).unwrap_or(0.0)),
                        shapes: !other.into_iter().any(is),
                        ticked: None,
                    };
                    // BodySlide only asks for those that it shows.
                    let is_odd = ["invert", "uv", "clamp", "hidden"].into_iter().any(is);
                    if is("zap") && !is_odd && slider.start[1] == 0.0 {
                        set.zaps.push(slider.name.clone());
                    }
                    // BodySlide counts both of two with the same name.
                    set.odd |= set.sliders.iter().any(|own| own.name == slider.name);
                    set.sliders.push(slider);
                }
            }
            (kind @ ("SliderSet" | "SliderSetAddOn"), true) => {
                let Some(mut set) = set.take().filter(|s| !s.output.is_empty()) else {
                    continue;
                };
                set.output = output(&folder, &set.output);
                let is_add_on = kind == "SliderSetAddOn" && set.base.is_some();
                all.push((set, is_add_on));
            }
            _ => (),
        }
    }
    Ok(Some(all))
}

/// Does the same for all of them, and gives the answers in their order.
pub fn in_parallel<T: Sync, R: Send>(all: &[T], work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    // Some take much longer than others, so each core takes the next one when it is ready.
    let next = AtomicUsize::new(0);
    let some = || {
        let ours = iter::from_fn(|| {
            let at = next.fetch_add(1, Ordering::Relaxed);
            Some((at, work(all.get(at)?)))
        });
        ours.collect::<Vec<_>>()
    };
    let cores = thread::available_parallelism().map_or(1, usize::from);
    let mut done: Vec<_> = thread::scope(|scope| {
        let threads = (0..cores.min(all.len())).map(|_| scope.spawn(some));
        let threads: Vec<_> = threads.collect();
        let done = threads.into_iter().flat_map(|one| one.join().unwrap());
        done.collect()
    });
    done.sort_by_key(|(at, _)| *at);
    done.into_iter().map(|(_, one)| one).collect()
}

/// FNV-1a, 64 bits. The one of Rust may change with its version.
/// The parts count as one text.
pub fn mix(print: u64, parts: &[&str]) -> u64 {
    // No text has the byte 255, so it keeps "a" and "bc" apart from "ab" and "c".
    let bytes = parts.iter().flat_map(|part| part.bytes()).chain([255]);
    let start = print ^ 0xcbf2_9ce4_8422_2325;
    bytes.fold(start, |all, byte| {
        (all ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// The files in a folder with size and time. Reading gigabytes of shapes would take too long.
fn content(folder: &Path) -> io::Result<String> {
    let mut all = String::new();
    // Its name can be one that no folder can have. Only the set that asks for it is at fault.
    if !folder.is_dir() {
        return Ok(all);
    }
    for path in entries(folder)? {
        // Windows can keep old values in the list of a folder if a file is a hard link, as all of
        // Atrium's are, so each file is asked.
        let about = fs::metadata(&path)?;
        if about.is_dir() {
            continue;
        }
        let time = about.modified()?.duration_since(UNIX_EPOCH);
        let seconds = time.unwrap_or_default().as_secs();
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        all += &format!("{name}|{}|{seconds}\n", about.len());
    }
    Ok(all)
}

fn output(path: &str, file: &str) -> String {
    let whole = format!("{path}\\{file}").replace('/', "\\");
    let parts: Vec<_> = whole.split('\\').filter(|part| !part.is_empty()).collect();
    parts.join("\\")
}

/// A missing file is an empty one: BodySlide writes its settings only when it needs them.
pub fn text(file: &Path) -> io::Result<String> {
    match fs::read(file) {
        Ok(bytes) => Ok(String::from_utf8_lossy(&bytes).into_owned()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(io::Error::new(e.kind(), format!("{}: {e}", file.display()))),
    }
}

/// The name for a mesh that somebody wears. These have one file for thin and one for heavy.
pub fn worn_name(file: &str) -> Option<&str> {
    let lower = file.to_ascii_lowercase();
    let name = lower.rsplit('\\').next()?;
    // Only the arms of what the player wears.
    let is_worn = name.ends_with("_1.nif") && !name.contains("1st") && stays_inside(file);
    is_worn.then(|| &file[..file.len() - "_1.nif".len()])
}

fn worn(folder: &Path, name: &str, found: &mut impl FnMut(String)) -> io::Result<()> {
    let about = |e: io::Error| io::Error::new(e.kind(), format!("{}: {e}", folder.display()));
    let entries = match fs::read_dir(folder) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        entries => entries.map_err(about)?,
    };
    for entry in entries {
        let entry = entry.map_err(about)?;
        let own = entry.file_name().to_string_lossy().into_owned();
        let path = format!("{name}\\{own}");
        if entry.file_type().map_err(about)?.is_dir() {
            // Only faces, but often more files than everything else together.
            if !own.eq_ignore_ascii_case("facegendata") {
                worn(&entry.path(), &path, found)?;
            }
        } else if let Some(mesh) = worn_name(&path) {
            found(mesh.to_owned());
        }
    }
    Ok(())
}

/// In the order of BodySlide: folders before files, both by name.
pub fn entries(folder: &Path) -> io::Result<Vec<PathBuf>> {
    let entries = match fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => {
            return Err(io::Error::new(
                e.kind(),
                format!("{}: {e}", folder.display()),
            ));
        }
    };
    let mut paths = entries
        .map(|e| Ok(e?.path()))
        .collect::<io::Result<Vec<_>>>()?;
    paths.sort_by_key(|p| (!p.is_dir(), p.to_string_lossy().to_lowercase()));
    Ok(paths)
}

fn files(folder: &Path, extension: &str) -> io::Result<Vec<PathBuf>> {
    let mut all = Vec::new();
    for path in entries(folder)? {
        if path.is_dir() {
            all.extend(files(&path, extension)?);
        } else if path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case(extension))
        {
            all.push(path);
        }
    }
    Ok(all)
}

#[test]
fn all_answers_come_in_their_order() {
    let all: Vec<u64> = (0..200).collect();
    // The first ones take the longest.
    let slow = |one: &u64| {
        thread::sleep(std::time::Duration::from_micros((200 - one) * 5));
        one * 2
    };
    assert!(
        in_parallel(&all, slow)
            .into_iter()
            .eq((0..200).map(|one| one * 2))
    );
    assert!(in_parallel(&[], slow).is_empty());
}
