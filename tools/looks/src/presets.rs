//! Which presets of BodySlide OBody NG uses. Read in the source of 5.3.3.
use crate::rules::{Sex, is_fine};
use shared::project::{Preset, Project};
use std::collections::HashSet;

/// It only looks into the folder itself, and leaves out those for clothing. Those with a name as if
/// they were for children are left out here, so nothing can give them, and so are those without a name,
/// which no list can name.
pub fn of_obody(project: &Project) -> Vec<&Preset> {
    let folder = project.folder.join("SliderPresets");
    let in_folder = |p: &&Preset| p.file.parent() == Some(&folder);
    let all = project.presets.iter().filter(in_folder);
    let all = all.filter(|p| !is_for_clothing(&p.name) && is_fine(&p.name));
    all.filter(|p| !p.name.trim().is_empty()).collect()
}

/// Of several with one name for one sex, the first that is for the body that is there. The window, the
/// list for the game and the rules must all mean the same one.
pub fn one_each(all: &mut Vec<&Preset>, is_foreign: impl Fn(&Preset) -> bool) {
    all.sort_by_cached_key(|preset| is_foreign(preset));
    let mut seen = HashSet::new();
    all.retain(|preset| seen.insert((preset.name.clone(), sex(preset) as usize)));
}

fn is_for_clothing(preset: &str) -> bool {
    has(
        preset,
        &[
            "cloth",
            "outfit",
            "nevernude",
            "bikini",
            "feet",
            "hands",
            "push",
            "cleavage",
            "armor",
        ],
    )
}

/// The body without a shape: no slider in it, or known by its name. The settings that OBody NG comes
/// with name four of these, so that nobody gets one by chance.
pub fn is_plain(preset: &Preset) -> bool {
    preset.plain || has(&preset.name, &["zeroed", "zero slider", "himbo zero"])
}

/// OBody NG knows the presets for men by the name of their slider set. All others are for women.
pub fn sex(preset: &Preset) -> Sex {
    if has(&preset.set, &["himbo", "talos", "sam", "sos", "savren"]) {
        return Sex::Male;
    }
    Sex::Female
}

fn has(text: &str, words: &[&str]) -> bool {
    let text = text.to_lowercase();
    words.iter().any(|word| text.contains(word))
}
