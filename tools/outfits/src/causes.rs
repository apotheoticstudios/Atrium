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

/// `faults` has what BodySlide says about each set, if it is there at all. The reason with the most
/// sets comes first.
pub fn causes(
    project: &Project,
    failed: &[&Set],
    faults: &HashMap<String, String>,
    output: &Path,
    body_slide: bool,
) -> Vec<Cause> {
    let mut all: Vec<Cause> = Vec::new();
    for set in failed {
        let said = faults.get(&set.name);
        let from = project.owner(&set.path).map(|own| own.name.clone());
        let of = from.as_deref().unwrap_or("A mod");
        let shapes = project.shapes(set);
        let (why, fix) = if shapes.as_ref().is_some_and(|file| !file.is_file()) {
            (
                format!("{of} is missing BodySlide files."),
                "Reinstall it, and select the BodySlide files if its installer asks.",
            )
        } else if shapes.is_some_and(|file| nif::whole(&file) == Some(false)) {
            (
                format!("{of} has a damaged file."),
                "Download it again and reinstall it.",
            )
        } else if set.fit.is_some() || set.via.is_some() {
            (
                "Atrium could not fit these to your body.".into(),
                "Check their mod pages for a version for your body.",
            )
        } else if !body_slide {
            (
                "Only BodySlide can build these.".into(),
                "Install “BodySlide and Outfit Studio” 6.1 or newer, deploy, then build again.",
            )
        } else if said.is_some_and(|said| said.starts_with(NO_MORPHS) || is_in(output, said)) {
            (
                "The new meshes could not be saved.".into(),
                "Free up space on the drive or allow BodySlide in your antivirus, then build again.",
            )
        } else if said.is_some() {
            (
                format!(
                    "BodySlide cannot read the files of {}.",
                    from.as_deref().unwrap_or("a mod")
                ),
                "Reinstall the mod, or look for an update.",
            )
        } else {
            (
                "BodySlide stopped without giving a reason.".into(),
                "Build again. If it keeps failing, reinstall BodySlide 6.1 or newer.",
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
