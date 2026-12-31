//! Says in plain words why sets were not built, and what to do. BodySlide says it for each set, in the
//! language that the user chose, so the files are looked at instead.
use crate::nif;
use crate::project::{NO_MORPHS, Project, Set};
use std::collections::HashMap;
use std::path::Path;

/// One reason, for all sets of one mod.
#[derive(Debug, PartialEq)]
pub struct Cause {
    pub why: String,
    pub fix: &'static str,
    pub from: Option<String>,
    pub sets: Vec<String>,
}

/// `faults` has what BodySlide says about each set. The reason with the most sets comes first.
pub fn causes(
    project: &Project,
    failed: &[&Set],
    faults: &HashMap<String, String>,
    output: &Path,
) -> Vec<Cause> {
    let mut all: Vec<Cause> = Vec::new();
    for set in failed {
        let said = faults.get(&set.name);
        let from = project.owner(&set.path).map(|own| own.name.clone());
        let of = from
            .as_ref()
            .map_or("A mod".into(), |name| format!("The mod {name}"));
        let shapes = project.shapes(set);
        let (why, fix) = if shapes.as_ref().is_some_and(|file| !file.is_file()) {
            (
                format!("{of} is missing files for BodySlide."),
                "Install it again. If its installer asks, choose the files for BodySlide.",
            )
        } else if shapes.is_some_and(|file| nif::whole(&file) == Some(false)) {
            (
                format!("{of} has a damaged file."),
                "Download and install it again.",
            )
        } else if said.is_some_and(|said| said.starts_with(NO_MORPHS) || is_in(output, said)) {
            (
                "The new meshes could not be saved.".into(),
                "Make room on the drive, or allow BodySlide in your virus scanner. Then build again.",
            )
        } else if said.is_some() {
            (
                format!(
                    "BodySlide cannot use the files of {}.",
                    from.as_deref().unwrap_or("a mod")
                ),
                "Install the mod again, or look for a newer version.",
            )
        } else {
            (
                "BodySlide ended before it was done, and does not say why.".into(),
                "Build again. If that does not help, install BodySlide again. It must be version 6.1 or newer.",
            )
        };
        match all.iter_mut().find(|cause| cause.why == why) {
            Some(cause) => cause.sets.push(set.name.clone()),
            None => all.push(Cause {
                from: from.filter(|name| why.contains(name.as_str())),
                why,
                fix,
                sets: vec![set.name.clone()],
            }),
        }
    }
    all.sort_by_key(|cause| std::cmp::Reverse(cause.sets.len()));
    all
}

/// Whether BodySlide names a file in the output folder. It mixes both kinds of separators.
fn is_in(output: &Path, said: &str) -> bool {
    let plain = |text: &str| text.replace('\\', "/").to_lowercase();
    let output = plain(&output.to_string_lossy());
    plain(said).contains(&output)
}
