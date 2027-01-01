//! The clothes of the game itself. Nearly everybody wears them, and they are in its archives.
use crate::plan::{Plan, sex};
use crate::project::{Mod, Project, entries, local, worn_name};
use crate::{archives, bodies};
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::{fs, io};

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

/// Notes what somebody can wear in the archives that the game loads. The last one wins, but every file
/// beside them wins over all. `plugins` is in the order of the game.
pub fn look_into(project: &mut Project, data: &Path, plugins: &[String]) -> io::Result<()> {
    let mut loose = project.worn()?;
    // Those of the last build are in Data too.
    loose.retain(|mesh| project.of_mod(&format!("{mesh}_1.nif")).is_some());
    let loose: HashSet<_> = loose.iter().map(|mesh| mesh.to_lowercase()).collect();
    for archive in loaded(data, plugins)? {
        let names = archives::names(&archive).unwrap_or_default();
        let worn = names.iter().filter_map(|name| worn_name(name));
        if is_own(&archive) {
            let all = worn.clone().map(|mesh| (mesh.to_owned(), archive.clone()));
            project.of_game.extend(all);
        }
        let mut worn = worn.filter(|mesh| !loose.contains(*mesh)).peekable();
        if worn.peek().is_some() && is_own(&archive) {
            let name = archive.file_name().unwrap_or_default();
            let (place, skyrim) = (usize::MAX, "Skyrim".to_owned());
            let own = project.mods.entry(name.to_string_lossy().to_lowercase());
            own.or_insert(Mod {
                place,
                name: skyrim,
            });
        }
        let worn = worn.map(|mesh| (mesh.to_owned(), archive.clone()));
        project.packed.extend(worn);
    }
    Ok(())
}

/// The archives with clothes, as they win over each other.
fn loaded(data: &Path, plugins: &[String]) -> io::Result<Vec<PathBuf>> {
    let files = entries(data)?.into_iter().filter_map(|file| {
        let name = file.file_name()?.to_string_lossy().to_lowercase();
        name.ends_with(".bsa").then_some((name, file))
    });
    let mut files: BTreeMap<_, _> = files.collect();
    // These have no plugin of their own.
    let start = |name: &&String| name.starts_with("skyrim - meshes");
    let mut names: Vec<_> = files.keys().filter(start).cloned().collect();
    names.push("skyrim - patch.bsa".into());
    let own = plugins.iter().filter_map(|plugin| plugin.rsplit_once('.'));
    names.extend(own.map(|(name, _)| format!("{}.bsa", name.to_lowercase())));
    Ok(names.iter().filter_map(|name| files.remove(name)).collect())
}

/// Whether the game itself brings this archive. Its clothes are for the bodies of the game.
pub fn is_own(archive: &Path) -> bool {
    let name = archive.file_name().unwrap_or_default();
    let name = name.to_string_lossy().to_lowercase();
    let known = ["dawnguard", "hearthfires", "dragonborn", "_resourcepack"];
    name.starts_with("skyrim - ")
        || known.iter().any(|own| name.strip_suffix(".bsa") == Some(own))
        // Such as "ccbgssse001-fish.bsa", from Bethesda's shop.
        || name.starts_with("cc") && name.get(5..8) == Some("sse")
}

/// Both files of these clothes, for somebody slim and somebody heavy. The name is in small letters.
pub fn unpack(archive: &Path, mesh: &str) -> [Option<Vec<u8>>; 2] {
    let files = ["_0.nif", "_1.nif"].map(|end| format!("{mesh}{end}"));
    let mut found = [None, None];
    // What cannot be read stays as it is.
    let _ = archives::read(
        archive,
        |name| files.iter().any(|own| own == name),
        |name, own| found[usize::from(name == files[1])] = Some(own.to_vec()),
    );
    found
}

/// A mesh of the installed body, loose or in an archive. `None` if it is not there or cannot be read.
pub fn read(project: &Project, data: &Path, mesh: &str) -> Option<Vec<u8>> {
    let loose = project.of_mod(mesh).and_then(|file| fs::read(file).ok());
    loose.or_else(|| {
        // shortcut: only those of the game. Read the ones of plugins too if a mod ever has its body in one.
        let mut all = loaded(data, &[]).ok()?.into_iter().rev();
        all.find_map(|archive| {
            let mut found = None;
            let _ = archives::read(
                &archive,
                |name| name == mesh,
                |_, own| found = Some(own.to_vec()),
            );
            found
        })
    })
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
