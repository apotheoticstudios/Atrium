//! A temporary folder that shows a profile's files under the names that they get in Data, for
//! LOOT, which reads a game folder and knows nothing of mods in a library. The files are links to
//! the ones in the library, so they take no space and LOOT must only read them.
use crate::{
    check,
    deployment::InData,
    library,
    path_key::{check_path, fold, plain_path},
    plugins::{self, Line, Plugin},
    preview::{at_top, Analysis, PreviewFile, ROOT},
    Failure, Result, Store, Target,
};
use std::{
    collections::HashSet,
    fs::{self, File},
    io::{self, ErrorKind},
    path::{Path, PathBuf},
};
use tempfile::TempDir;

/// Goes away when it is dropped.
pub struct View {
    /// The real game folder. Only for reading.
    pub game: PathBuf,
    /// Stands in for Data, where its files win over those of the game.
    pub data: PathBuf,
    /// Stands in for the folder that has plugins.txt.
    pub local: PathBuf,
    /// The load order of the profile, and where the file of each plugin is.
    pub plugins: Vec<(Plugin, PathBuf)>,
    library: PathBuf,
    _dir: TempDir,
}

impl Store {
    /// Shows the plugins and archives of a profile. `analysis` is the result of a check of that
    /// profile. `View::add` brings in what else is needed.
    pub fn view(&self, target: &Target, analysis: &Analysis) -> Result<View> {
        let _guard = library::lock(&self.1)?;
        check(&self.0, target)?;
        let game = self.selected_game()?;
        let game = game
            .filter(|game| game.valid && game.source != "demo")
            .ok_or(Failure::new(
                "NO_GAME",
                "Choose your Skyrim folder in Launcher first. LOOT also has to look at the files of the game.",
            ))?;
        let game = PathBuf::from(plain_path(&game.folder));
        refuse_ghosts(&game)?;

        let dir = tempfile::Builder::new()
            .prefix("loot-")
            .tempdir_in(self.1.join("staging"))?;
        let [data, local] = ["Data", "Local"].map(|name| dir.path().join(name));
        fs::create_dir(&data)?;
        fs::create_dir(&local)?;
        let order = self.load_order(&target.id, analysis)?;
        let lines = order.iter().filter(|plugin| !plugin.fixed);
        let lines: Vec<_> = lines.map(Line::from).collect();
        fs::write(local.join("Plugins.txt"), plugins::write(&lines))?;
        let place = |plugin: Plugin| {
            // shortcut: LOOT still sees the other files of a deployment to the game in Data, even
            // if this profile does not have them. Give it a copy of the folder if its advice about
            // a profile that is not deployed gets confusing.
            let path = match (&plugin.variant_id, self.in_data(&fold(&plugin.name))?) {
                (None, InData::Own) => game.join("Data").join(&plugin.name),
                (None, InData::Placed(Some(original))) => {
                    let path = data.join(&plugin.name);
                    link(&original, &path)?;
                    path
                }
                _ => data.join(&plugin.name),
            };
            Ok((plugin, path))
        };
        let view = View {
            plugins: order.into_iter().map(place).collect::<Result<_>>()?,
            library: self.1.clone(),
            _dir: dir,
            game,
            data,
            local,
        };
        view.link(analysis, |file| {
            at_top(&file.key, &["esp", "esm", "esl", "bsa"])
        })?;
        Ok(view)
    }

    /// Where the lists of LOOT and the user's own rules for it are.
    pub fn loot_folder(&self) -> Result<PathBuf> {
        let folder = self.1.join("loot");
        library::directory(&folder)?;
        Ok(folder)
    }
    /// Where the rules for LOOT are that a profile has for itself. If there is no such file, it
    /// uses those that all other profiles share.
    pub fn loot_rules(&self, profile: &str) -> Result<PathBuf> {
        loot_rules(&self.1, profile)
    }
}

pub(crate) fn loot_rules(library: &Path, profile: &str) -> Result<PathBuf> {
    let folder = library.join("loot");
    library::directory(&folder)?;
    Ok(folder.join(format!("userlist-{profile}.yaml")))
}

impl View {
    /// Adds the files that have one of these names. A name is a path in Data, or a folder with a
    /// pattern behind it, which adds everything that is directly in that folder.
    pub fn add(&self, analysis: &Analysis, names: &HashSet<String>) -> Result<()> {
        let (mut files, mut folders) = (HashSet::new(), HashSet::new());
        for name in names {
            let above = name.strip_prefix("../").map(|name| format!("{ROOT}{name}"));
            let name = above.as_ref().unwrap_or(name);
            let (folder, _) = name.rsplit_once('/').unwrap_or_default();
            // LOOT takes only these characters as a sign of a pattern.
            if !name.contains(['\\', ':', '*', '?', '|']) {
                files.extend(check_path(name, false).map(|(_, key)| key));
            } else if folder.is_empty() {
                folders.insert(String::new());
            } else if let Some((path, key)) = check_path(folder, false) {
                // LOOT stops looking for a pattern where this folder does not exist, even if the
                // game folder has it.
                if above.is_none() {
                    fs::create_dir_all(self.data.join(path))?;
                }
                folders.insert(key);
            }
        }
        let _guard = library::lock(&self.library)?;
        self.link(analysis, |file| {
            let folder = file.key.rsplit_once('/').map_or("", |(folder, _)| folder);
            files.contains(&file.key) || folders.contains(folder)
        })
    }

    fn link(&self, analysis: &Analysis, wanted: impl Fn(&PreviewFile) -> bool) -> Result<()> {
        for file in analysis.files.iter().filter(|file| wanted(file)) {
            let mut providers = file.providers.iter();
            let Some(winner) = providers.find(|p| p.variant_id == file.winner_id) else {
                continue;
            };
            let from = library::object(&self.library, &winner.digest, false)?;
            // LOOT finds what is beside SkyrimSE.exe in the folder around Data.
            let to = match file.key.starts_with(ROOT) {
                true => self._dir.path().join(&file.path[ROOT.len()..]),
                false => self.data.join(&file.path),
            };
            fs::create_dir_all(to.parent().unwrap_or(&self.data))?;
            link(&from, &to)?;
        }
        Ok(())
    }
}

fn link(from: &Path, to: &Path) -> io::Result<()> {
    // Some drives cannot link files. This must never write to a name that exists, since that can
    // be a link to the file in the library.
    let copy = |_| io::copy(&mut File::open(from)?, &mut File::create_new(to)?).map(drop);
    match fs::hard_link(from, to).or_else(copy) {
        // LOOT can do without a file that the library lost.
        Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::AlreadyExists) => Ok(()),
        result => result,
    }
}

/// LOOT removes the ending .ghost of a plugin that is always on, which would change the game
/// folder. Wrye Bash adds it to switch plugins off.
fn refuse_ghosts(game: &Path) -> Result<()> {
    let data = game.join("Data");
    for name in plugins::always_on(game) {
        if !data.join(&name).exists() && data.join(format!("{name}.ghost")).exists() {
            return Err(Failure::new(
                "GHOST",
                "Skyrim always loads this plugin, but its name ends in .ghost. Remove that ending from the file in the Data folder, then try again.",
            )
            .about(name));
        }
    }
    Ok(())
}
