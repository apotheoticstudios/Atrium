//! What the outfit builder knows about bodies and about the folder of BodySlide, and what the tool
//! for NPC clothing knows about groups of people and the rules of SPID and SkyPatcher.
#[path = "../../outfits/src/bodies.rs"]
pub mod bodies;
#[path = "../../clothing/src/groups.rs"]
pub mod groups;
/// For the tests in `texture.rs`.
#[cfg(test)]
#[path = "../../clothing/tests/made_nif/mod.rs"]
mod made_nif;
#[path = "../../outfits/src/nif.rs"]
pub mod nif;
#[path = "../../clothing/src/person.rs"]
pub mod person;
#[path = "../../outfits/src/plan.rs"]
pub mod plan;
#[path = "../../outfits/src/project.rs"]
pub mod project;
#[path = "../../clothing/src/skypatcher.rs"]
pub mod skypatcher;
#[path = "../../clothing/src/spid.rs"]
pub mod spid;
#[path = "../../clothing/src/tags.rs"]
pub mod tags;
#[path = "../../clothing/src/texture.rs"]
pub mod texture;
#[path = "../../outfits/src/xml.rs"]
pub mod xml;

use bodies::{Body, Sex};
use plan::Answers;
use project::{Preset, Project};

/// The bodies whose own mesh can be built.
pub fn installed(project: &Project, sex: Sex) -> Vec<&'static Body> {
    let mesh = match sex {
        Sex::Female => "\\femalebody",
        Sex::Male => "\\malebody",
    };
    let sets = project.sets.iter().filter(|s| s.key().ends_with(mesh));
    let only = Project {
        sets: sets.cloned().collect(),
        ..Project::default()
    };
    let [women, men] = plan::plan(&only, &Answers::default(), false).installed;
    let names = match sex {
        Sex::Female => women,
        Sex::Male => men,
    };
    names.into_iter().filter_map(bodies::by_name).collect()
}

/// The bodies that a preset names, by its groups first.
pub fn bodies_of_preset(preset: &Preset) -> Vec<&'static Body> {
    let groups = preset.groups.iter();
    let named: Vec<_> = groups.flat_map(|g| bodies::named_in(g)).collect();
    if named.is_empty() {
        return bodies::named_in(&format!("{} {}", preset.set, preset.name));
    }
    named
}
