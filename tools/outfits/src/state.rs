//! Remembers in the output folder what each mesh was built from. So a page can say that a new build
//! is needed, and a build only makes what has changed.
use crate::plan::Build;
use crate::project::{Set, local, mix, stays_inside, text};
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::{fs, io};

const FILE: &str = "Atrium build.txt";
/// With another number, everything is built again.
const HEAD: &str = "Atrium outfits 1. Written for each build, changes are lost.";

#[derive(Debug, PartialEq)]
pub enum Status {
    Built,
    /// BodySlide could not build it, and nothing has changed since then.
    Failed,
    /// It is new, it has changed, or its mesh is gone.
    New,
}

struct Line {
    print: u64,
    /// `None` if a build has begun and did not get to it.
    built: Option<bool>,
    weights: bool,
    output: String,
}

pub struct State {
    folder: PathBuf,
    lines: BTreeMap<String, Line>,
    /// Meshes that no set makes. A search for them takes long, so the last build notes them.
    pub no_files: Option<Vec<String>>,
    /// The presets that were chosen without the user, such as `3BA=Mine`. A new mod with another one
    /// does not change the shape of everybody.
    pub automatic: Vec<String>,
    /// What the mesh of the mod has and ours has not, such as "hands". By our mesh.
    pub lost: BTreeMap<String, String>,
    /// The file that says how the cloth of our mesh moves. By our mesh.
    pub physics: BTreeMap<String, String>,
    /// How much of the body still comes through our mesh, and where most of it was. By our mesh.
    pub through: BTreeMap<String, String>,
    /// The preset that each body was built with, as a number.
    shapes: BTreeMap<String, u64>,
    /// How many outfits a build left for BodySlide. Not a part of what is kept.
    pub rest: usize,
}

const LOST: &str = "lost: ";
const PHYSICS: &str = "physics: ";
const THROUGH: &str = "through: ";
const NO_FILES: &str = "no files: ";
const AUTOMATIC: &str = "automatic: ";
const SHAPE: &str = "shape: ";

impl State {
    pub fn read(folder: &Path) -> io::Result<Self> {
        let text = text(&folder.join(FILE))?;
        let mut lines = BTreeMap::new();
        let mut no_files = None;
        let mut automatic = Vec::new();
        let mut lost = BTreeMap::new();
        let mut physics = BTreeMap::new();
        let mut through = BTreeMap::new();
        let mut shapes = BTreeMap::new();
        for line in text.strip_prefix(HEAD).unwrap_or_default().lines() {
            if let Some(mesh) = line.strip_prefix(NO_FILES) {
                let all = no_files.get_or_insert_with(Vec::new);
                all.extend((!mesh.is_empty()).then(|| mesh.to_owned()));
            }
            automatic.extend(line.strip_prefix(AUTOMATIC).map(str::to_owned));
            for (what, all) in [
                (LOST, &mut lost),
                (PHYSICS, &mut physics),
                (THROUGH, &mut through),
            ] {
                let parts = line.strip_prefix(what).and_then(|l| l.split_once('\t'));
                all.extend(parts.map(|(is, mesh)| (mesh.to_owned(), is.to_owned())));
            }
            let shape = line.strip_prefix(SHAPE).and_then(|l| l.split_once(' '));
            shapes.extend(shape.and_then(|(print, body)| {
                let print = u64::from_str_radix(print, 16).ok()?;
                Some((body.to_owned(), print))
            }));
            let parts: Vec<_> = line.splitn(4, ' ').collect();
            if let [print, built, weights, output] = parts[..]
                && let Ok(print) = u64::from_str_radix(print, 16)
                && stays_inside(output)
            {
                let line = Line {
                    print,
                    built: ["failed", "built"]
                        .iter()
                        .position(|w| *w == built)
                        .map(|at| at > 0),
                    weights: weights == "2",
                    output: output.to_owned(),
                };
                lines.insert(output.to_lowercase(), line);
            }
        }
        Ok(Self {
            folder: folder.to_owned(),
            lines,
            no_files,
            automatic,
            lost,
            physics,
            through,
            shapes,
            rest: 0,
        })
    }

    /// There was a build, whatever is left of it.
    pub fn exists(&self) -> bool {
        self.folder.join(FILE).exists()
    }

    pub fn status(&self, build: &Build, set: &Set) -> Status {
        match self.lines.get(&set.key()) {
            Some(line) if line.print != print(build, set) => Status::New,
            Some(line) if line.built == Some(false) => Status::Failed,
            Some(line)
                if line.built.is_some() && set.meshes().iter().all(|m| self.path(m).exists()) =>
            {
                Status::Built
            }
            _ => Status::New,
        }
    }

    /// Why a set has to be built, for a page. `None` if it is not `Status::New`.
    pub fn why(&self, build: &Build, set: &Set) -> Option<&'static str> {
        if self.status(build, set) != Status::New {
            return None;
        }
        let Some(line) = self.lines.get(&set.key()) else {
            return Some("new");
        };
        if line.print == print(build, set) {
            return Some(if line.built.is_none() {
                "stopped"
            } else {
                "gone"
            });
        }
        let shape = self.shapes.get(build.body.name);
        let is_other = shape.is_some_and(|old| *old != shape_of(build));
        Some(if is_other { "shape" } else { "changed" })
    }

    /// Whether the last build that tried it did not finish it.
    pub fn begun(&self, build: &Build, set: &Set) -> bool {
        let line = self.lines.get(&set.key());
        line.is_some_and(|line| line.built.is_none() && line.print == print(build, set))
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// Where a mesh is.
    pub fn path(&self, mesh: &str) -> PathBuf {
        self.folder.join(local(mesh))
    }

    /// How far a build is. Not a part of what is kept.
    pub fn progress(&self) -> PathBuf {
        self.folder.join("Atrium progress.txt")
    }

    pub fn note(&mut self, build: &Build, set: &Set, built: Option<bool>) {
        let line = Line {
            print: print(build, set),
            built,
            weights: set.weights,
            output: set.output.clone(),
        };
        self.lines.insert(set.key(), line);
        self.lost.remove(&set.key());
        self.physics.remove(&set.key());
        self.through.remove(&set.key());
        self.shapes
            .insert(build.body.name.to_owned(), shape_of(build));
    }

    /// Meshes of an earlier build that no set makes any more. In the game they would still win
    /// over those of the mods.
    pub fn old(&self, builds: &[Build]) -> Vec<String> {
        let sets = builds.iter().flat_map(|b| &b.sets);
        let keys: HashSet<_> = sets.map(Set::key).collect();
        let old = self.lines.iter().filter(|(key, _)| !keys.contains(*key));
        old.map(|(_, line)| line.output.clone()).collect()
    }

    pub fn delete(&mut self, output: &str) -> io::Result<()> {
        let Some(line) = self.lines.remove(&output.to_lowercase()) else {
            return Ok(());
        };
        self.lost.remove(&output.to_lowercase());
        self.physics.remove(&output.to_lowercase());
        self.through.remove(&output.to_lowercase());
        let meshes: &[&str] = if line.weights {
            &["_0.nif", "_1.nif", ".tri"]
        } else {
            &[".nif", ".tri"]
        };
        for end in meshes {
            match fs::remove_file(self.path(&(line.output.clone() + end))) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
                _ => (),
            }
        }
        Ok(())
    }

    pub fn write(&self) -> io::Result<()> {
        let mut text = format!("{HEAD}\n");
        for (body, print) in &self.shapes {
            text += &format!("{SHAPE}{print:016x} {body}\n");
        }
        for line in self.lines.values() {
            let built = match line.built {
                Some(true) => "built",
                Some(false) => "failed",
                None => "begun",
            };
            let weights = if line.weights { 2 } else { 1 };
            text += &format!("{:016x} {built} {weights} {}\n", line.print, line.output);
        }
        for preset in &self.automatic {
            text += &format!("{AUTOMATIC}{preset}\n");
        }
        for (what, all) in [
            (LOST, &self.lost),
            (PHYSICS, &self.physics),
            (THROUGH, &self.through),
        ] {
            for (mesh, is) in all {
                text += &format!("{what}{is}\t{mesh}\n");
            }
        }
        // An empty one says that there are none.
        for mesh in self
            .no_files
            .iter()
            .flat_map(|all| [""].into_iter().chain(all.iter().map(String::as_str)))
        {
            text += &format!("{NO_FILES}{mesh}\n");
        }
        fs::create_dir_all(&self.folder)?;
        // Whole or not at all, also if the computer goes off now.
        let new = self.folder.join(format!("{FILE}.new"));
        fs::write(&new, text)?;
        fs::rename(new, self.folder.join(FILE))
    }
}

fn shape_of(build: &Build) -> u64 {
    mix(build.preset.print, &[&build.preset.name])
}

/// Another preset with the same name or sliders is another shape as well.
fn print(build: &Build, set: &Set) -> u64 {
    let preset = &build.preset;
    let mut text = format!("{} {} {}", set.name, preset.name, preset.print);
    // Only these are built in another way.
    for start in &build.starts {
        let own = set.sliders.iter().filter(|own| own.name == start.name);
        if own.into_iter().any(|own| own.start != start.start) {
            text += &format!(" {} {:?}", start.name, start.start);
        }
    }
    mix(set.print, &[&text])
}
