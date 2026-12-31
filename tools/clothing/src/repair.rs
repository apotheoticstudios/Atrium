//! Newer versions of KID, Base Object Swapper and two others only read a folder of their own, and
//! skip the files of older mods. This puts copies of them where the installed version reads.
use crate::check::{PROGRAMS, dll, files};
use serde::Serialize;
use std::path::Path;
use std::{fs, io};

/// How copies are recognised, also after they are in the Data folder as a mod.
const MARK: &str = "; Copied by Atrium from the other folder. Changes are lost.\n";
const BOM: &[u8] = "\u{feff}".as_bytes();

#[derive(Debug, Default, Serialize)]
pub struct Repaired {
    copied: Vec<String>,
    /// Copies from before, whose file is gone or in the right folder now.
    removed: Vec<String>,
}

pub fn repair(data: &Path, output: &Path) -> io::Result<Repaired> {
    let mut repaired = Repaired::default();
    for program in PROGRAMS.iter().filter(|program| !program.folder.is_empty()) {
        // Without the program nothing is known, so the copies from before stay.
        let Some(dll) = dll(&data.join("SKSE/Plugins"), program.dll)? else {
            continue;
        };
        let reads = program.reads(&dll);
        let old = if reads.is_empty() { program.folder } else { "" };
        let mut copies = Vec::new();
        for path in files(&data.join(old), false)? {
            let name = path.file_name().unwrap_or_default();
            if !program.is_named(&name.to_string_lossy()) {
                continue;
            }
            let text = fs::read(&path)?;
            let there = read(&data.join(reads).join(name))?;
            if is_copy(&text) || there.is_some_and(|there| !is_copy(&there)) {
                continue;
            }
            let place = Path::new(reads).join(name);
            let copy = output.join(&place);
            let before = read(&copy)?;
            if before.as_ref().is_some_and(|before| !is_copy(before)) {
                let why = format!("{} is not from Atrium", place.display());
                return Err(io::Error::new(io::ErrorKind::AlreadyExists, why));
            }
            // The mark must be behind the first bytes that say how the text is written.
            let start = if text.starts_with(BOM) { BOM.len() } else { 0 };
            let text = [&text[..start], MARK.as_bytes(), &text[start..]].concat();
            if before.is_none_or(|before| before != text) {
                fs::create_dir_all(output.join(reads))?;
                fs::write(&copy, text)?;
            }
            repaired.copied.push(shown(&place));
            copies.push(copy);
        }
        for folder in ["", program.folder] {
            for path in files(&output.join(folder), false)? {
                let name = path.file_name().unwrap_or_default();
                let is_ours = program.is_named(&name.to_string_lossy()) && !copies.contains(&path);
                if is_ours && is_copy(&fs::read(&path)?) {
                    fs::remove_file(&path)?;
                    repaired.removed.push(shown(&Path::new(folder).join(name)));
                }
            }
        }
    }
    Ok(repaired)
}

fn read(path: &Path) -> io::Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

fn is_copy(text: &[u8]) -> bool {
    let text = text.strip_prefix(BOM).unwrap_or(text);
    text.starts_with(MARK.as_bytes())
}

/// The same on Windows and elsewhere.
pub fn shown(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}
