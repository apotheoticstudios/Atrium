//! The Data folder, with files that are not deployed yet.
use std::collections::BTreeMap;
use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

/// Paths in it can have both kinds of slashes, and upper and lower case do not matter.
#[derive(Clone, Debug, Default)]
pub struct Data {
    /// Itself, without what is not deployed yet.
    pub folder: PathBuf,
    /// In lower case, with the path as it is spelled, and where the file is. `None` if it will be
    /// gone.
    over: BTreeMap<String, (String, Option<PathBuf>)>,
}

impl Data {
    pub fn new(folder: impl Into<PathBuf>) -> Self {
        Self {
            folder: folder.into(),
            over: BTreeMap::new(),
        }
    }

    /// `list` has a line for each file that counts instead of the one in the folder: its path in
    /// Data, a tab, and where it is, or nothing if it will be gone. No path on Windows can have a
    /// tab.
    pub fn over(folder: impl Into<PathBuf>, list: &Path) -> io::Result<Self> {
        let mut data = Self::new(folder);
        for line in fs::read_to_string(list)?.lines() {
            // Without the tab, nobody knows what is meant, and a wrong result would be kept.
            let (path, file) = line.split_once('\t').ok_or(ErrorKind::InvalidData)?;
            let path = path.replace('\\', "/");
            let file = (!file.is_empty()).then(|| file.into());
            data.over.insert(path.to_lowercase(), (path, file));
        }
        Ok(data)
    }

    /// Where this file is, if it is there.
    pub fn find(&self, file: &str) -> Option<PathBuf> {
        let file = file.replace('\\', "/");
        match self.over.get(&file.to_lowercase()) {
            Some((_, place)) => place.clone(),
            None => Some(self.folder.join(file)).filter(|path| path.exists()),
        }
    }

    /// The files directly in a folder of Data, `""` for Data itself, by their names as they are
    /// spelled. None if only the folder in Data is not there.
    pub fn files(&self, folder: &str) -> io::Result<Vec<(String, PathBuf)>> {
        self.list(folder, false)
    }

    /// The same with those in the folders in it, like `folder/file`.
    pub fn files_below(&self, folder: &str) -> io::Result<Vec<(String, PathBuf)>> {
        self.list(folder, true)
    }

    fn list(&self, folder: &str, deep: bool) -> io::Result<Vec<(String, PathBuf)>> {
        let folder = folder.replace('\\', "/");
        let (mut files, mut folders) = (BTreeMap::new(), vec![String::new()]);
        while let Some(inner) = folders.pop() {
            let entries = match fs::read_dir(self.folder.join(&folder).join(&inner)) {
                Err(e) if e.kind() == ErrorKind::NotFound && !folder.is_empty() => continue,
                entries => entries?,
            };
            for entry in entries {
                let entry = entry?;
                let name = format!("{inner}{}", entry.file_name().to_string_lossy());
                if !entry.file_type()?.is_dir() {
                    files.insert(name.to_lowercase(), (name, entry.path()));
                } else if deep {
                    folders.push(name + "/");
                }
            }
        }
        let start = match &*folder {
            "" => String::new(),
            folder => folder.to_lowercase() + "/",
        };
        let depth = start.matches('/').count();
        for (key, (path, file)) in &self.over {
            let Some(key) = key.strip_prefix(&start) else {
                continue;
            };
            if !deep && key.contains('/') {
                continue;
            }
            match file {
                Some(file) => {
                    let name = path.splitn(depth + 1, '/').last().unwrap_or(path);
                    files.insert(key.into(), (name.into(), file.clone()));
                }
                None => drop(files.remove(key)),
            }
        }
        Ok(files.into_values().collect())
    }
}
