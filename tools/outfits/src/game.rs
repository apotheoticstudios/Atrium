//! The clothes of the game itself. Nearly everybody wears them, and they are in its archives.
use crate::plan::{Plan, sex};
use crate::project::{Project, entries, local};
use crate::{archives, bodies};
use std::collections::HashSet;
use std::path::Path;

/// Bodies for which nearly none of them is built. Whoever only installed the body cannot know that
/// these need files of their own.
pub fn without(plan: &Plan, data: &Path) -> Vec<&'static str> {
    // UBE only wears what is in its own folder.
    let builds = plan.builds.iter();
    let builds: Vec<_> = builds.filter(|b| !b.body.name.starts_with("UBE")).collect();
    if builds.is_empty() {
        return Vec::new();
    }
    let name = |path: &Path| path.file_name().map(|n| n.to_string_lossy().to_lowercase());
    let mut files = entries(data).unwrap_or_default();
    files.retain(|file| {
        name(file).is_some_and(|n| n.starts_with("skyrim - meshes") && n.ends_with(".bsa"))
    });
    // Another program says if one of them is damaged.
    let names = files
        .iter()
        .flat_map(|file| archives::names(file).unwrap_or_default());
    let clothes: Vec<_> = names
        .filter_map(|name| {
            let is_worn = ["meshes\\armor\\", "meshes\\clothes\\"]
                .iter()
                .any(|folder| name.starts_with(folder));
            // Only the arms of what the player wears.
            let mesh = name.strip_suffix("_1.nif").filter(|n| !n.contains("1st"))?;
            (is_worn && !bodies::is_for_children(mesh)).then(|| (sex(mesh), mesh.to_owned()))
        })
        .collect();
    let left: HashSet<_> = plan
        .left
        .iter()
        .map(|left| left.mesh.to_lowercase())
        .collect();

    let without = builds.into_iter().filter(|build| {
        let own: HashSet<_> = build.sets.iter().map(|set| set.key()).collect();
        // A mod can also bring them as they are.
        let is_changed = |mesh: &str| {
            let file = || data.join(local(&format!("{mesh}_1.nif")));
            own.contains(mesh) || left.contains(mesh) || file().exists()
        };
        let all = clothes
            .iter()
            .filter(|(sex, _)| *sex == Some(build.body.sex));
        let changed = all.clone().filter(|(_, mesh)| is_changed(mesh)).count();
        changed * 10 < all.count()
    });
    without.map(|build| build.body.name).collect()
}

/// Looks which of the meshes that are left out come without a finished one. Some mods only bring
/// the files for BodySlide, and without a build nobody sees their clothing.
pub fn look_for_bare(plan: &mut Plan, project: &Project, data: &Path) {
    let ends = ["_1.nif", "_0.nif", ".nif"];
    let files = |mesh: &str| ends.map(|end| format!("{mesh}{end}"));
    let is_loose = |mesh: &str| {
        let own = |file: &String| project.of_mod(file).is_some_and(|file| file.is_file());
        files(mesh).iter().any(own)
    };
    let mut bare: Vec<_> = plan
        .left
        .iter_mut()
        .filter(|left| !is_loose(&left.mesh))
        .collect();
    if bare.is_empty() {
        return;
    }
    let packed = packed(data, ".nif");
    for left in &mut bare {
        left.bare = !files(&left.mesh.to_lowercase())
            .iter()
            .any(|file| packed.contains(file));
    }
}

/// The files with this ending in all archives.
fn packed(data: &Path, ending: &str) -> HashSet<String> {
    let mut all = entries(data).unwrap_or_default();
    all.retain(|file| {
        file.extension()
            .is_some_and(|end| end.eq_ignore_ascii_case("bsa"))
    });
    let names = all
        .iter()
        .flat_map(|file| archives::names(file).unwrap_or_default());
    names.filter(|name| name.ends_with(ending)).collect()
}

/// Which of these files in Data are not there, and not in an archive either.
pub fn missing<'a>(files: impl Iterator<Item = &'a String>, data: &Path) -> HashSet<&'a String> {
    let mut gone: HashSet<_> = files.collect();
    gone.retain(|file| !data.join(local(file)).is_file());
    if !gone.is_empty() {
        let packed = packed(data, ".xml");
        gone.retain(|file| !packed.contains(&file.to_lowercase()));
    }
    gone
}
