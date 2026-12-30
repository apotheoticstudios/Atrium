//! Tells BodySlide where the game is and where its output goes.
//!
//! It only takes `--targetdir` together with an outfit to build. What it builds from its own window
//! goes where its `Config.xml` says, or into the game. That file is beside the program, and its mod
//! brings it.
use crate::{
    handover::{read, write, WRITE_PROTECTED},
    Failure, Result, Store, Target,
};
use std::path::{Path, MAIN_SEPARATOR};

const FILE: &str = "Config.xml";
const END: &str = "</Config>";
const DAMAGED: Failure = Failure::new(
    "BODYSLIDE_SETTINGS",
    "These settings of BodySlide are damaged, so it would write into the game folder. Reinstall its mod, then try again.",
);

impl Store {
    /// Gives BodySlide the folders of this profile. It must not start if that fails.
    pub(crate) fn settle_bodyslide(
        &self,
        program: &Path,
        target: &Target,
        output: &str,
    ) -> Result<()> {
        let data = self.folder_for(Some(target), program, "data")?;
        settle(&program.with_file_name(FILE), data.as_deref(), output)
    }
}

fn settle(path: &Path, data: Option<&str>, output: &str) -> Result<()> {
    let damaged = || DAMAGED.about(path.display());
    let old = read(path)?;
    let old = match &old {
        Some(text) => std::str::from_utf8(text).map_err(|_| damaged())?,
        None => "<Config>\n</Config>\n",
    };
    let mut text = old.to_owned();
    if let Some(data) = data {
        text = set(&text, "GameDataPath", data).ok_or_else(damaged)?;
        // Its first window, which asks for the game, starts out with this one.
        if let Some((before, rest)) = text.split_once("<GameDataPaths>") {
            if let Some((paths, after)) = rest.split_once("</GameDataPaths>") {
                if let Some(paths) = replace(paths, "SkyrimSpecialEdition", data) {
                    text = format!("{before}<GameDataPaths>{paths}</GameDataPaths>{after}");
                }
            }
        }
    }
    text = set(&text, "OutputDataPath", output).ok_or_else(damaged)?;
    if text == old {
        return Ok(());
    }
    // Windows would refuse to replace it.
    if path.metadata().is_ok_and(|m| m.permissions().readonly()) {
        return Err(WRITE_PROTECTED.about(path.display()));
    }
    // This makes a new file. The old one can be the same as one in the library.
    write(path, text.as_bytes())
}

/// Puts a folder into an element of the document, which gets it if it has none.
fn set(text: &str, name: &str, folder: &str) -> Option<String> {
    if text.contains(&format!("<{name}>")) || text.contains(&format!("<{name}/>")) {
        return replace(text, name, folder);
    }
    let (before, after) = text.split_at(text.rfind(END)?);
    Some(format!("{before}    {}\n{after}", element(name, folder)))
}
fn replace(text: &str, name: &str, folder: &str) -> Option<String> {
    let new = element(name, folder);
    let (open, close, empty) = (
        format!("<{name}>"),
        format!("</{name}>"),
        format!("<{name}/>"),
    );
    if let Some(start) = text.find(&open) {
        let end = start + text[start..].find(&close)? + close.len();
        return Some(format!("{}{new}{}", &text[..start], &text[end..]));
    }
    text.contains(&empty)
        .then(|| text.replacen(&empty, &new, 1))
}
/// BodySlide saves folders with a separator at the end, and puts the names of files right behind.
fn element(name: &str, folder: &str) -> String {
    let folder = folder.trim_end_matches(MAIN_SEPARATOR);
    let folder = folder.replace('&', "&amp;").replace('<', "&lt;");
    format!("<{name}>{folder}{MAIN_SEPARATOR}</{name}>")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn its_settings_keep_everything_else() {
        let dir = tempfile::tempdir().unwrap();
        let (own, path) = (dir.path().join("blob"), dir.path().join(FILE));
        let s = MAIN_SEPARATOR;
        let old = "\u{feff}<Config>\n    <TargetGame>4</TargetGame>
    <GameDataFiles>\n        <SkyrimSpecialEdition>Skyrim - Misc.bsa</SkyrimSpecialEdition></GameDataFiles>
    <GameDataPaths>\n        <Skyrim>old</Skyrim>\n        <SkyrimSpecialEdition></SkyrimSpecialEdition></GameDataPaths>
    <GameDataPath/>\n    <OutputDataPath>elsewhere</OutputDataPath>\n    <!-- Notes -->\n</Config>\n";
        fs::write(&own, old).unwrap();
        fs::hard_link(&own, &path).unwrap();
        settle(&path, Some("/Games & more/Data"), "/one").unwrap();
        let data = format!("/Games &amp; more/Data{s}");
        let expected = old
            .replace(
                "<SkyrimSpecialEdition></",
                &format!("<SkyrimSpecialEdition>{data}</"),
            )
            .replace(
                "<GameDataPath/>",
                &format!("<GameDataPath>{data}</GameDataPath>"),
            )
            .replace("elsewhere", &format!("/one{s}"));
        assert_eq!(fs::read_to_string(&path).unwrap(), expected);
        // The library keeps its own.
        assert_eq!(fs::read_to_string(&own).unwrap(), old);
        // Another profile only changes where the output goes.
        settle(&path, None, "/two").unwrap();
        let expected = expected.replace("/one", "/two");
        assert_eq!(fs::read_to_string(&path).unwrap(), expected);
    }

    #[test]
    fn settings_that_are_missing_or_damaged() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE);
        settle(&path, None, "/one").unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains(&element("OutputDataPath", "/one")), "{text}");
        for damaged in ["", "<Config>", "<Config><OutputDataPath></Config>"] {
            fs::write(&path, damaged).unwrap();
            let failure = settle(&path, None, "/one").unwrap_err();
            assert_eq!(failure.code, "BODYSLIDE_SETTINGS");
            assert_eq!(fs::read_to_string(&path).unwrap(), damaged);
        }
    }
}
