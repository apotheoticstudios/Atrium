//! Tells Nemesis where the game is.
//!
//! What its `nemesis.ini` says counts without a check, and Nemesis saves the folder of each start
//! there. Only without it does it look in the registry, and stops if that is not the folder above
//! its own. So with two copies of Skyrim, it would work in the wrong one, or not at all.
use crate::{
    handover::{read, write, WRITE_PROTECTED},
    Result, Store,
};
use std::path::{Path, MAIN_SEPARATOR};

const FILE: &str = "nemesis.ini";
const KEY: &str = "SkyrimDataDirectory";

impl Store {
    /// Gives Nemesis the game that Atrium uses. It must not start if that fails.
    pub(crate) fn settle_nemesis(&self, program: &Path) -> Result<()> {
        match self.folder_for(None, program, "data")? {
            Some(data) => settle(&program.with_file_name(FILE), &data),
            None => Ok(()),
        }
    }
}

/// Its own line is the first one, as Nemesis writes it. The others can have any encoding.
fn settle(path: &Path, data: &str) -> Result<()> {
    let old = read(path)?;
    let text = old.as_deref().unwrap_or_default();
    let others = text.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(text);
    let mut new = format!("{KEY}={data}{MAIN_SEPARATOR}\r\n").into_bytes();
    for line in others.split_inclusive(|byte| *byte == b'\n') {
        let key = line.split(|byte| *byte == b'=').next().unwrap_or_default();
        if !key.trim_ascii().eq_ignore_ascii_case(KEY.as_bytes()) {
            new.extend(line);
        }
    }
    if new == text {
        return Ok(());
    }
    // Windows would refuse to replace it.
    if path.metadata().is_ok_and(|m| m.permissions().readonly()) {
        return Err(WRITE_PROTECTED.about(path.display()));
    }
    // This makes a new file. The old one can be the same as one in the library.
    write(path, &new)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn its_settings_keep_every_other_line() {
        let dir = tempfile::tempdir().unwrap();
        let (own, path) = (dir.path().join("blob"), dir.path().join(FILE));
        let mine = format!("{KEY}=/Skyrim/Data{MAIN_SEPARATOR}\r\n").into_bytes();
        settle(&path, "/Skyrim/Data").unwrap();
        assert_eq!(fs::read(&path).unwrap(), mine);

        // 0.84-beta does not save it as UTF-8.
        let old = b"\xEF\xBB\xBFMaxAnimation=10000\r\nskyrimdatadirectory = D:\\Spi\xE9l\\Data\\\r\n\r\nfirst=false";
        fs::write(&own, old).unwrap();
        fs::remove_file(&path).unwrap();
        fs::hard_link(&own, &path).unwrap();
        settle(&path, "/Skyrim/Data").unwrap();
        let expected = [&mine[..], b"MaxAnimation=10000\r\n\r\nfirst=false"].concat();
        assert_eq!(fs::read(&path).unwrap(), expected);
        // The library keeps its own.
        assert_eq!(fs::read(&own).unwrap(), old);
    }

    #[test]
    fn settings_that_cannot_be_written_stay_as_they_are() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE);
        settle(&path, "/one").unwrap();
        let writable = path.metadata().unwrap().permissions();
        let mut locked = writable.clone();
        locked.set_readonly(true);
        fs::set_permissions(&path, locked).unwrap();
        // Nothing has to change.
        settle(&path, "/one").unwrap();
        assert_eq!(settle(&path, "/two").unwrap_err().code, "WRITE_PROTECTED");
        assert!(fs::read_to_string(&path).unwrap().contains("=/one"));
        fs::set_permissions(&path, writable).unwrap();
    }
}
