//! What the settings of RaceMenu turn off, as its source reads them.
use crate::files::Files;
use crate::paints::Area;
use atrium_plugins::Data;
use std::path::{Path, PathBuf};
use std::{env, fs, io};

/// The texts of both files. The second one of the user counts first.
pub struct Settings([String; 2]);

impl Settings {
    pub fn read(files: &Files) -> io::Result<Self> {
        let text = |name| -> io::Result<String> {
            match files.data.find(&format!("SKSE/Plugins/{name}")) {
                Some(file) => Ok(String::from_utf8_lossy(&fs::read(file)?).into_owned()),
                None => Ok(String::new()),
            }
        };
        Ok(Self([text("skee64_custom.ini")?, text("skee64.ini")?]))
    }

    /// `None` if the usual value counts, and for all of these that is on.
    fn number(&self, headline: &str, key: &str) -> Option<u32> {
        let [own, usual] = &self.0;
        let value = [own, usual].into_iter().find_map(|text| {
            let is_headline = |line: &&str| line.starts_with('[');
            let mut lines = text.lines().map(str::trim);
            lines.find(|line| {
                let name = line.strip_prefix('[').and_then(|line| line.split_once(']'));
                name.is_some_and(|(name, _)| name.trim().eq_ignore_ascii_case(headline))
            })?;
            let mut lines = lines.take_while(|line| !is_headline(line));
            let value = lines.find_map(|line| {
                let (name, value) = line.split_once('=')?;
                name.trim().eq_ignore_ascii_case(key).then_some(value)
            })?;
            Some(value.trim().trim_matches(['"', '\''])).filter(|value| !value.is_empty())
        })?;
        let end = value.find(|c: char| !c.is_ascii_digit());
        value[..end.unwrap_or(value.len())].parse().ok()
    }

    pub fn is_off(&self, headline: &str, key: &str) -> bool {
        self.number(headline, key) == Some(0)
    }

    /// Why nobody gets a shape, and the setting for that.
    pub fn against_shapes(&self) -> Option<Off> {
        let key = "bEnableBodyMorph";
        let off = self.is_off("Features", key);
        off.then(|| Off::new("RaceMenu changes no shapes", key))
    }

    /// The same for paints on these parts of the body.
    pub fn against_paints(&self, areas: &[Area]) -> Vec<Off> {
        let key = "bEnableOverlays";
        if !areas.is_empty() && self.is_off("Features", key) {
            return vec![Off::new("RaceMenu shows no tattoos", key)];
        }
        let mut all = Vec::new();
        for area in areas {
            let (title, headline) = match area {
                Area::Body => ("RaceMenu shows no tattoos on the body", "Overlays/Body"),
                Area::Hands => ("RaceMenu shows no tattoos on hands", "Overlays/Hands"),
                Area::Feet => ("RaceMenu shows no tattoos on feet", "Overlays/Feet"),
                Area::Face => ("RaceMenu shows no tattoos on faces", "Overlays/Face"),
            };
            let of_face = [
                ("Features", "bEnableFaceOverlays"),
                ("Hooks", "bFaceOverlays"),
            ];
            let mut of_face = of_face.into_iter().filter(|_| *area == Area::Face);
            if let Some((_, key)) = of_face.find(|(headline, key)| self.is_off(headline, key)) {
                all.push(Off::new(title, key));
            } else if self.is_off(headline, "iNumOverlays") {
                all.push(Off::new(title, &format!("iNumOverlays:{headline}")));
            }
        }
        all
    }
}

/// A setting that turns off what the rules give.
pub struct Off {
    pub title: &'static str,
    /// Its name, and the headline too if there are several with this name.
    pub setting: String,
}

impl Off {
    fn new(title: &'static str, setting: &str) -> Self {
        let setting = setting.into();
        Self { title, setting }
    }
}

/// The version of Skyrim. `None` if the program of the game does not say it.
pub fn game_version(data: &Data) -> Option<[u32; 3]> {
    let folder = data.folder.canonicalize().ok()?;
    version_of(&folder.with_file_name("SkyrimSE.exe"))
}

/// Is Microsoft's C++ runtime missing or too old for our engine? Before 14.38 the first lock of a
/// DLL from a newer compiler crashes the game (`stl/src/mutex.cpp` of Microsoft's STL).
pub fn is_runtime_old() -> bool {
    let Some(windows) = env::var_os("SystemRoot") else {
        return false;
    };
    let runtime = PathBuf::from(windows).join("System32/msvcp140.dll");
    version_of(&runtime).is_none_or(|version| version < [14, 38, 0])
}

/// What a program or DLL says of itself.
fn version_of(file: &Path) -> Option<[u32; 3]> {
    let file = fs::read(file).ok()?;
    let key: Vec<_> = "ProductVersion\0".bytes().flat_map(|c| [c, 0]).collect();
    // It is near the end of a large file.
    let at = file.windows(key.len()).rposition(|part| part == key)?;
    let text = file[at + key.len()..].iter().step_by(2);
    let text = text.skip_while(|c| **c == 0).take_while(|c| **c != 0);
    let text: String = text.map(|c| char::from(*c)).collect();
    let mut numbers = text.split('.').map_while(|number| number.parse().ok());
    Some([numbers.next()?, numbers.next()?, numbers.next()?])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_are_read_as_racemenu_reads_them() {
        let read = |own: &str, usual: &str| {
            let settings = Settings([own.into(), usual.into()]);
            settings.number("Overlays/Body", "iNumOverlays")
        };
        let usual = "[Overlays/Hands]\r\niNumOverlays=1\r\n[overlays/body]\r\n; iNumOverlays=2\r\n\
             inumoverlays = 6 ; of six\r\niNumOverlays=7\r\n[Overlays/Feet]\r\niNumOverlays=3";
        assert_eq!(read("", usual), Some(6));
        assert_eq!(read("[Overlays/Body]\niNumOverlays=0", usual), Some(0));
        for nothing in [
            "[Overlays/Body]\niNumOverlays=",
            "iNumOverlays=9",
            "[Overlays/Body]\n[Overlays/Feet]\niNumOverlays=9",
        ] {
            assert_eq!(read(nothing, usual), Some(6), "{nothing}");
            assert_eq!(read(nothing, ""), None, "{nothing}");
        }
        assert_eq!(read("", "[Overlays/Body]\niNumOverlays=many"), None);
    }
}
