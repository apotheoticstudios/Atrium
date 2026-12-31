//! What our part in the game needs. Without it, SKSE asks at each start of Skyrim whether to quit,
//! or the game crashes.
use std::path::{Path, PathBuf};
use std::{env, fs};

type Version = [u32; 3];

/// Older ones have other structures, and our part refuses them.
const OLDEST: Version = [1, 6, 1170];
/// Before it, the first lock of a DLL from a newer compiler crashes (`stl/src/mutex.cpp` of
/// Microsoft's STL).
const RUNTIME: Version = [14, 38, 0];

/// What is missing: `skyrim` if the game is too old, and otherwise `skyui`, `library` for Address
/// Library, and `runtime` for the one of Microsoft's compiler.
pub fn lacks(data: &Path) -> Vec<&'static str> {
    let folder = data.canonicalize().unwrap_or_default();
    // If it does not say its version, nobody knows whether something is missing for it.
    let game = version_of(&folder.with_file_name("SkyrimSE.exe"));
    if game.is_some_and(|game| game < OLDEST) {
        return vec!["skyrim"];
    }
    let library = game.map(|[a, b, c]| format!("SKSE/Plugins/versionlib-{a}-{b}-{c}-0.bin"));
    let windows = env::var_os("SystemRoot").map(PathBuf::from);
    let runtime = windows.map(|windows| version_of(&windows.join("System32/msvcp140.dll")));
    [
        ("skyui", !data.join("SkyUI_SE.esp").is_file()),
        (
            "library",
            library.is_some_and(|file| !data.join(file).is_file()),
        ),
        (
            "runtime",
            runtime.is_some_and(|found| found.is_none_or(|found| found < RUNTIME)),
        ),
    ]
    .into_iter()
    .filter_map(|(what, is_missing)| is_missing.then_some(what))
    .collect()
}

/// What a program or DLL says of itself.
fn version_of(file: &Path) -> Option<Version> {
    let file = fs::read(file).ok()?;
    let key: Vec<_> = "ProductVersion\0".bytes().flat_map(|c| [c, 0]).collect();
    // It is near the end of a large file.
    let at = file.windows(key.len()).rposition(|part| part == key)?;
    let text = file[at + key.len()..].chunks(2).map(|pair| pair[0]);
    let text = text.skip_while(|c| *c == 0).take_while(|c| *c != 0);
    let text: String = text.map(char::from).collect();
    let mut numbers = text.split('.').map_while(|number| number.parse().ok());
    Some([numbers.next()?, numbers.next()?, numbers.next()?])
}
