//! What is wrong with a profile, why a mod does not seem to do anything, and whether every file is
//! still what it was.
#[cfg(test)]
mod tests;

use crate::{
    check, clothing,
    deployment::InData,
    events::EventQuery,
    installer::is_known,
    launcher::{distinct, kind_of, small_text, steam_roots, Check},
    library::{self, digest_of, object, stored, Progress},
    looks, mod_settings,
    needs::Need,
    path_key::fold,
    place::{at_once, OPENING},
    plugins,
    preview::{at_top, digest, forget, is_linked, Analysis, Provider, Winners, PLUGINS},
    priority, read_rows,
    runs::{Certainty, Places, MADE},
    unpack::{
        self, hex,
        threads::{self, Shared},
    },
    update::{is_list, OWN},
    Failure, Inspect, Result, Store, Target,
};
use rusqlite::{params, OptionalExtension};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    path::{Path, PathBuf},
    sync::OnceLock,
};

/// Names in one problem.
const MOST: usize = 100;
/// Those whose reports Atrium can read.
const LOGGERS: [&str; 4] = [
    "skse/plugins/crashlogger.dll",
    "skse/plugins/crashloggersse.dll",
    "skse/plugins/trainwreck.dll",
    "dllplugins/netscriptframework.runtime.dll",
];

// Pages on Nexus Mods.
const SKSE: u32 = 30379;
const ADDRESS_LIBRARY: u32 = 32444;
const CRASH_LOGGER: u32 = 59818;
/// Backported Extended ESL Support.
const NEWER_PLUGINS: u32 = 106_441;
const SKYHUD: u32 = 463;

#[derive(Clone, Debug, Default, Serialize)]
pub struct Problem {
    /// The same problem has the same key every time.
    pub key: String,
    /// blocked, warning or hint. Skyrim does not start with the first.
    pub level: &'static str,
    pub title: String,
    pub text: String,
    pub files: Vec<String>,
    /// The versions of mods that it is about.
    pub mods: Vec<String>,
    /// What would help: enable, disable, reinstall, run, or nothing that Atrium can do.
    pub fix: Option<&'static str>,
    /// The page on Nexus Mods of a mod that would help.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page: Option<u32>,
    /// What is missing, if it is about something that mods need.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub need: Option<Need>,
    /// All that would do, if only one of several is needed.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<Need>,
    pub silenced: bool,
}

/// What a mod does in a profile.
#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModStory {
    /// In words, the most important first. Empty if everything of it is in the game.
    pub reasons: Vec<String>,
    pub enabled: bool,
    pub deployed: bool,
    pub files: usize,
    /// Those that Skyrim gets from this mod.
    pub wins: usize,
    /// Those that another mod replaces with the same contents.
    pub same: usize,
    pub hidden: usize,
    /// Who replaces the others, and how many.
    pub lost: Vec<(String, usize)>,
    pub plugins: Vec<StoryPlugin>,
}
#[derive(Debug, Serialize)]
pub struct StoryPlugin {
    pub name: String,
    pub enabled: bool,
    pub missing: Vec<String>,
}

/// How the files of Skyrim differ from what Steam installed.
#[derive(Debug, Default, PartialEq, Serialize)]
pub struct GameFiles {
    pub missing: Vec<String>,
    /// They have another size.
    pub changed: Vec<String>,
    /// How many are as large as they should be.
    pub same: usize,
}

/// A file that is not what it was.
#[derive(Debug, PartialEq, Serialize)]
pub struct Damage {
    /// blobs for the files of mods, archives, backups, or game for what a deployment put there.
    pub place: &'static str,
    pub name: String,
    pub missing: bool,
    /// The versions of mods that need it.
    pub mods: Vec<String>,
}
#[derive(Debug, Default, Serialize)]
pub struct Verified {
    pub files: u64,
    pub bytes: u64,
    pub damaged: Vec<Damage>,
}

impl Store {
    /// Everything that may go wrong with this profile, the most important first. Answering false to
    /// `progress` stops it.
    pub fn problems(
        &mut self,
        target: &Target,
        places: &Places,
        progress: &mut unpack::Report<'_>,
    ) -> Result<Vec<Problem>> {
        let state = self.launch_state(Some(target.clone()), true, true, Some(progress))?;
        let skse = state.game.as_ref().is_some_and(|game| game.skse);
        // Launch deploys by itself, so it is no problem if a profile is not deployed.
        let checks = state.checks.into_iter();
        let checks = checks.filter(|check| check.level != "ok" && check.label != "Deployment");
        let mut all: Vec<_> = checks.map(|check| from_check(check, skse)).collect();
        let request = Inspect {
            target: target.clone(),
            draft: None,
        };
        if let Some(analysis) = self.inspect(request, None)?.analysis {
            self.solve_plugins(&target.id, &analysis, &mut all)?;
            all.extend(idle_mods(&analysis));
            all.extend(self.odd_mods(&analysis)?);
            all.extend(self.outdated(&target.id, &analysis)?);
            all.extend(self.update_due(target)?);
            all.extend(self.skyhud(&analysis)?);
            all.extend(self.damaged_settings(mod_settings::PROGRAM.find(), target, &analysis));
            let game = state.game.map(|game| PathBuf::from(game.folder));
            all.extend(game.as_deref().and_then(|game| lost_keys(&analysis, game)));
            let data = game.map(|game| game.join("Data"));
            let logger = LOGGERS.iter().any(|name| {
                analysis.files.iter().any(|file| file.key == *name)
                    // Somebody can have put it there without Atrium.
                    || data.as_ref().is_some_and(|data| data.join(name).is_file())
                        && matches!(self.in_data(name), Ok(InData::Own))
            });
            let skse = analysis
                .files
                .iter()
                .any(|file| file.key.starts_with("skse/plugins/") && file.key.ends_with(".dll"));
            if skse && !logger {
                all.push(Problem {
                    key: "NO_CRASH_LOGGER".into(),
                    level: "hint",
                    title: "No crash logger".into(),
                    text: "Without Crash Logger SSE or Trainwreck, nothing says where Skyrim crashed, and Atrium can only guess the cause.".into(),
                    page: Some(CRASH_LOGGER),
                    ..Problem::default()
                });
            }
        }
        all.extend(self.unmet_needs(&target.id)?);
        all.extend(self.last_run(&target.id)?);
        if let Some(game) = self.selected_game()? {
            all.extend(folder_problems(&game.folder, places));
        }

        // It can be here already.
        let sql = "SELECT 1 FROM nexus_files WHERE mod_id=?1 AND NOT EXISTS(
            SELECT 1 FROM profile_mods p JOIN nexus_files n ON n.variant_id=p.variant_id
            WHERE p.profile_id=?2 AND p.enabled AND n.mod_id=?1)";
        let mut is_off = self.0.prepare(sql)?;
        for problem in all.iter_mut().filter(|problem| problem.fix.is_none()) {
            if problem.page.is_some() && is_off.exists(params![problem.page, target.id])? {
                problem.fix = Some("enable");
            }
        }

        let sql = "SELECT key FROM silenced WHERE profile_id=?1";
        let mut find = self.0.prepare(sql)?;
        let silenced = find.query_map([&target.id], |r| r.get::<_, String>(0))?;
        let silenced = silenced.collect::<rusqlite::Result<HashSet<_>>>()?;
        for problem in &mut all {
            problem.silenced = problem.level != "blocked" && silenced.contains(&problem.key);
        }
        let place = |level| {
            ["blocked", "warning", "hint"]
                .iter()
                .position(|l| *l == level)
        };
        all.sort_by_key(|problem| (problem.silenced, place(problem.level)));
        Ok(all)
    }

    /// What helps with plugins that keep Skyrim from starting.
    fn solve_plugins(&self, profile: &str, analysis: &Analysis, all: &mut [Problem]) -> Result<()> {
        let is_plugin = |p: &&mut Problem| p.level == "blocked" && at_top(&fold(&p.key), &PLUGINS);
        let mut stuck = all.iter_mut().filter(is_plugin).peekable();
        if stuck.peek().is_none() {
            return Ok(());
        }
        let plugins = {
            let _guard = library::lock(&self.1)?;
            self.load_order(profile, analysis)?
        };
        for problem in stuck {
            let key = fold(&problem.key);
            let lacks = |p: &&plugins::Plugin| p.missing.iter().any(|name| fold(name) == key);
            let mut needed_by = plugins
                .iter()
                .filter(|p| p.enabled)
                .filter(lacks)
                .peekable();
            if needed_by.peek().is_some() {
                problem.title = format!("{} is missing", problem.key);
                let mods = self.mods_with(profile, &problem.key)?;
                (problem.fix, problem.mods) = if mods.is_empty() {
                    let by = needed_by.filter_map(|plugin| plugin.variant_id.clone());
                    (Some("disable"), distinct(by))
                } else {
                    // With one of them on, the profile only leaves out this file.
                    let is_on = mods.iter().any(|id| analysis.order.contains(id));
                    ((!is_on).then_some("enable"), mods)
                };
            } else if let Some(plugin) = plugins.iter().find(|p| fold(&p.name) == key) {
                problem.title = format!("{} can’t be loaded", problem.key);
                problem.mods.extend(plugin.variant_id.clone());
                // Without a number it is over the limit, and any other one could go as well.
                problem.fix = plugin.index.as_ref().map(|_| "disable");
            }
            problem.fix = problem.fix.filter(|_| !problem.mods.is_empty());
        }
        Ok(())
    }

    /// Hides a problem of a profile, or shows it again. One that stops Skyrim always shows.
    pub fn silence(&self, target: &Target, key: &str, silent: bool) -> Result<()> {
        check(&self.0, target)?;
        let sql = match silent {
            true => "INSERT OR IGNORE INTO silenced VALUES(?1,?2)",
            false => "DELETE FROM silenced WHERE profile_id=?1 AND key=?2",
        };
        self.0.execute(sql, params![target.id, key])?;
        Ok(())
    }

    /// Mods without anything that Skyrim or its tools read, most often one folder too deep.
    fn odd_mods(&self, analysis: &Analysis) -> Result<Option<Problem>> {
        let mut odd: BTreeSet<&String> = analysis.order.iter().collect();
        for file in &analysis.files {
            // SKSE plugins read many a list at the top of Data, such as `*_DISTR.ini`.
            let is_ini = at_top(&file.key, &[".ini"]);
            if is_known(&file.key) || is_list(&file.key) || is_ini {
                for provider in &file.providers {
                    odd.remove(&provider.variant_id);
                }
            }
        }
        let seen = analysis.files.iter().flat_map(|file| &file.providers);
        let seen: HashSet<_> = seen.map(|p| &p.variant_id).collect();
        odd.retain(|id| seen.contains(*id));
        let text = "Nothing in these mods has a name or a folder that Skyrim reads. Install them again and choose the folder that belongs into Data.";
        Ok(
            about_mods("WRONG_FOLDER", "Nothing for Skyrim", text, odd, analysis).map(|problem| {
                Problem {
                    level: "warning",
                    fix: Some("reinstall"),
                    ..problem
                }
            }),
        )
    }

    /// SkyHUD without its settings, since its installer suggests no preset. The person has to pick
    /// one, because it changes how the game looks.
    fn skyhud(&self, analysis: &Analysis) -> Result<Option<Problem>> {
        let find = |key: &str| analysis.files.iter().find(|file| file.key == key);
        // Its installer has it as an archive or as loose files. Other mods have a hudmenu.swf too.
        let own = [
            "skyhud.bsa",
            "skyhud.esp",
            "interface/skyhud/compassmarkerart.swf",
        ];
        let own = own.into_iter().filter_map(find);
        let own: Vec<_> = own.flat_map(|file| &file.providers).collect();
        if own.is_empty() || find("interface/skyhud/skyhud.txt").is_some() {
            return Ok(None);
        }
        // A patch can have these files too, but not the presets.
        let sql = "SELECT digest FROM archives WHERE variant_id=?1 AND choices IS NOT NULL";
        let mut installer = self.0.prepare(sql)?;
        let mut mods = Vec::new();
        for provider in own {
            let archive = installer.query_row([&provider.variant_id], |r| r.get::<_, String>(0));
            if let Some(digest) = archive.optional()? {
                if stored(&self.1, &digest)?.is_some() {
                    mods.push(provider.variant_id.clone());
                    break;
                }
            }
        }
        let text = match mods.is_empty() {
            false => "SkyHUD shows a warning in the game until you choose a preset.",
            true => "SkyHUD shows a warning in the game until you choose a preset. The library does not have its installer, so download it again.",
        };
        Ok(Some(Problem {
            key: "SKYHUD_PRESET".into(),
            level: "warning",
            title: "SkyHUD has no settings file".into(),
            text: text.into(),
            fix: (!mods.is_empty()).then_some("reinstall"),
            page: Some(SKYHUD),
            mods,
            ..Problem::default()
        }))
    }

    /// Tools that ran before something changed that their output depends on.
    fn outdated(&self, profile: &str, analysis: &Analysis) -> Result<Vec<Problem>> {
        let lines = self.saved_lines(profile)?;
        let lines: Vec<_> = lines
            .iter()
            .filter(|line| line.enabled)
            .map(|line| line.key())
            .collect();
        let files = || analysis.files.iter().map(|f| (f.key.as_str(), winner(f)));
        let files_of = analysis.files.iter();
        let whole = files_of.map(|f| (f.key.as_str(), &*f.providers, winner(f)));
        // Each does the same work, so somebody who changed to another one is done with the last.
        const BEHAVIOUR: [&str; 3] = ["pandora", "nemesis", "fnis"];
        let mut last: BTreeMap<String, (String, Option<String>, bool)> = BTreeMap::new();
        {
            let sql = "SELECT json_extract(details,'$.tool'),subject,json_extract(details,'$.reads'),
                json_extract(details,'$.captured') IS NOT NULL
                FROM events WHERE kind='tool' AND profile_id=?1 AND json_extract(details,'$.tool') IS NOT NULL
                AND COALESCE(json_extract(details,'$.said'),json_extract(details,'$.verdict'))='good'
                ORDER BY id";
            let db = self.2.db();
            let mut find = db.prepare(sql)?;
            let mut rows = find.query([profile])?;
            while let Some(row) = rows.next()? {
                let kind: String = row.get(0)?;
                if BEHAVIOUR.contains(&&*kind) {
                    last.retain(|kind, _| !BEHAVIOUR.contains(&&**kind));
                }
                last.insert(kind, (row.get(1)?, row.get(2)?, row.get(3)?));
            }
        }
        // Nothing that it made is in the game if its mod is off.
        let mut rows = read_rows(&self.0, profile)?;
        rows.retain(|row| row.enabled);
        let mut unused = Vec::new();
        for (kind, (name, _, captured)) in &last {
            if *captured && self.last_made(&rows, name)?.is_none() {
                unused.push(kind.clone());
            }
        }
        last.retain(|kind, _| !unused.contains(kind));
        let mut all = Vec::new();
        for (kind, (name, then, _)) in &last {
            let now = inputs(kind, whole.clone(), &lines, &self.counted(kind, profile)?);
            if now.is_some() && then.is_some() && now != *then {
                all.push(Problem {
                    key: format!("OUTDATED_OUTPUT:{kind}"),
                    level: "warning",
                    title: format!("{name} should run again"),
                    text: format!("Mods changed that {name} works with, so what it made may not fit any more."),
                    fix: Some("run"),
                    ..Problem::default()
                });
            }
        }
        let animations = files().any(|(key, _)| {
            key.starts_with("nemesis_engine/mod/")
                || key.starts_with("pandora_engine/mod/")
                || (key.contains("/fnis_") && key.ends_with("_list.txt"))
        });
        // A mod can also bring what such a tool made elsewhere.
        let made = files().any(|(key, _)| key.ends_with("/behaviors/0_master.hkx"));
        if animations && !made && !BEHAVIOUR.iter().any(|kind| last.contains_key(*kind)) {
            all.push(Problem {
                key: "NEEDS_BEHAVIOUR".into(),
                level: "warning",
                title: "Animations need a tool".into(),
                text: "Mods add animations that only work after Pandora, Nemesis or FNIS ran. Without that, characters can stand with their arms stretched out.".into(),
                fix: Some("run"),
                ..Problem::default()
            });
        }
        Ok(all)
    }

    /// The last start of Skyrim, if it did not end well.
    fn last_run(&self, profile: &str) -> Result<Option<Problem>> {
        let query = EventQuery {
            kinds: vec!["game".into()],
            profile_id: Some(profile.into()),
            limit: 1,
            ..EventQuery::default()
        };
        let Some(run) = self.2.list(&query)?.pop() else {
            return Ok(None);
        };
        let detail = |name: &str| run.details.get(name).and_then(|v| v.as_str());
        let verdict = detail("said").or(detail("verdict"));
        let what = match verdict {
            Some("crashed") => "Skyrim crashed last time",
            Some("hung") => "Skyrim stopped responding last time",
            Some("notStarted") => "Skyrim did not start last time",
            _ => return Ok(None),
        };
        let causes = self.run_report(run.id)?.causes;
        let cause = causes
            .iter()
            .find(|cause| !cause.old && cause.certainty != Certainty::Hint);
        let cause = cause.or(causes.first());
        Ok(Some(Problem {
            key: format!("LAST_RUN:{}", run.id),
            level: "warning",
            title: what.into(),
            text: cause.map_or_else(
                || "No log or report says why.".into(),
                |cause| cause.text.clone(),
            ),
            files: cause
                .and_then(|cause| cause.file.clone())
                .into_iter()
                .collect(),
            ..Problem::default()
        }))
    }

    /// Why a mod does what it does, for somebody who sees nothing of it in the game.
    pub fn explain_mod(&mut self, target: &Target, id: &str) -> Result<ModStory> {
        let request = Inspect {
            target: target.clone(),
            draft: None,
        };
        let report = self.inspect(request, None)?;
        let row = report.order.iter().find(|row| row.variant_id == id);
        let row = row.ok_or(Failure::new(
            "MISSING_MOD",
            "This profile does not have this mod.",
        ))?;
        let deployment = self.deployment_state()?;
        let mut story = ModStory {
            enabled: row.enabled,
            deployed: deployment.has(target),
            ..ModStory::default()
        };
        let sql = "SELECT COUNT(*) FROM variant_files WHERE variant_id=?1";
        story.files = self.0.query_row(sql, [id], |r| r.get(0))?;
        let reasons = &mut story.reasons;
        if !row.enabled {
            reasons.push("It is disabled in this profile.".into());
        }
        let Some(analysis) = report.analysis.filter(|_| row.enabled) else {
            if row.enabled {
                reasons.push(
                    "The rules of this profile form a loop, so nothing can be deployed.".into(),
                );
            }
            return Ok(story);
        };

        let mut lost: HashMap<&String, usize> = HashMap::new();
        let mut listed = 0;
        let mut names = HashSet::new();
        for file in &analysis.files {
            let Some(own) = file.providers.iter().find(|p| p.variant_id == id) else {
                continue;
            };
            listed += 1;
            if file.winner_id == id {
                story.wins += 1;
            } else if winner(file).digest == own.digest {
                story.same += 1;
            } else {
                *lost.entry(&file.winner_id).or_default() += 1;
            }
            if at_top(&file.key, &PLUGINS) {
                names.insert(file.key.clone());
            }
        }
        story.hidden = story.files.saturating_sub(listed);
        let label = |id: &String| analysis.labels.get(id).unwrap_or(id).clone();
        story.lost = lost
            .into_iter()
            .map(|(id, count)| (label(id), count))
            .collect();
        story.lost.sort_by(|a, b| (b.1, &a.0).cmp(&(a.1, &b.0)));
        if story.files == 0 {
            reasons.push("The library has no files of it. Install it again.".into());
        } else if story.hidden == story.files {
            reasons.push("This profile leaves out all of its files.".into());
        } else if story.wins == 0 && !story.lost.is_empty() {
            let who: Vec<_> = story
                .lost
                .iter()
                .take(3)
                .map(|(name, _)| name.as_str())
                .collect();
            reasons.push(format!(
                "Other mods replace all of its files: {}.",
                who.join(", ")
            ));
        } else if let Some((name, count)) = story.lost.first() {
            let all: usize = story.lost.iter().map(|(_, count)| count).sum();
            let files = story.files;
            reasons.push(match story.lost.len() {
                1 => format!("{name} replaces {all} of its {files} files."),
                _ => format!(
                    "Other mods replace {all} of its {files} files, {name} most of them ({count})."
                ),
            });
        }
        let plugins = {
            let _guard = library::lock(&self.1)?;
            self.load_order(&target.id, &analysis)?
        };
        for plugin in plugins
            .into_iter()
            .filter(|p| names.contains(&fold(&p.name)))
        {
            if !plugin.enabled {
                reasons.push(format!("Its plugin {} is disabled.", plugin.name));
            } else if let Some(master) = plugin.missing.first() {
                reasons.push(format!(
                    "Its plugin {} needs {master}, which is missing.",
                    plugin.name
                ));
            }
            story.plugins.push(StoryPlugin {
                name: plugin.name,
                enabled: plugin.enabled,
                missing: plugin.missing,
            });
        }
        let lacks = self.lacked_by(&target.id, id)?;
        if !lacks.is_empty() {
            reasons.push(format!("It needs {}.", lacks.join(", ")));
        }
        if !story.deployed {
            reasons.push(match &deployment.deployed {
                Some(other) if other.id != target.id => {
                    format!(
                        "The profile {} is in the game now. Deploy this one.",
                        other.name
                    )
                }
                Some(_) => "The profile changed after its last deployment. Deploy it again.".into(),
                None => "Nothing is deployed, so Skyrim does not see any mod.".into(),
            });
        }
        Ok(story)
    }

    /// Compares Skyrim's own files with the list that Steam keeps. What Atrium replaced on purpose
    /// does not count.
    /// shortcut: a change that keeps the size stays unseen. Steam's list has a SHA-1 for that,
    /// which needs another package.
    pub fn check_game_files(&self) -> Result<GameFiles> {
        const OTHER: Failure = Failure::new(
            "NOT_FROM_STEAM",
            "Only Steam keeps a list of the original files. For GOG and Epic, repair the game in their own launcher.",
        );
        let game = self.selected_game()?.filter(|game| game.valid);
        let game = game.ok_or(Failure::new("NO_GAME", "Choose your Skyrim folder first."))?;
        let folder = Path::new(&game.folder);
        // steamapps/common/Skyrim Special Edition
        let apps = folder.parent().and_then(Path::parent).ok_or(OTHER)?;
        let acf = small_text(&apps.join("appmanifest_489830.acf")).ok_or(OTHER)?;
        let mut caches: Vec<_> = steam_roots()
            .iter()
            .map(|root| root.join("depotcache"))
            .collect();
        caches.push(apps.join("depotcache"));
        caches.extend(apps.parent().map(|library| library.join("depotcache")));
        let own = |failure: atrium_scan::Failure| Failure {
            code: failure.code,
            message: failure.message,
        };
        let originals = atrium_scan::originals(&acf, &caches).map_err(own)?;
        let list = atrium_scan::list(folder, |_| false, |_| true).map_err(own)?;
        let compared = atrium_scan::compare(&originals, &list);
        let mut find = self.0.prepare(
            "SELECT 1 FROM managed_files m JOIN deployment d WHERE d.game=1 AND m.path_key=?1",
        )?;
        let mut foreign = |path: &str| -> Result<bool> { Ok(!find.exists([fold(path)])?) };
        let mut files = GameFiles {
            same: compared.same_size.len(),
            ..GameFiles::default()
        };
        for original in compared.missing {
            if foreign(&original.path)? {
                files.missing.push(original.path.clone());
            }
        }
        for found in compared.other_size {
            // Atrium or another tool changed the version. A repair would bring the newest one back.
            if game.runtime.is_some() && fold(&found.path) == "skyrimse.exe" {
                return Err(Failure::new(
                    "OTHER_VERSION",
                    "The list of Steam is for another version of Skyrim than the one in this folder, so Atrium cannot compare them.",
                ));
            }
            if foreign(&found.path)? {
                files.changed.push(found.path);
            }
        }
        Ok(files)
    }

    /// Reads every file of the library and of the deployment again, without trusting what Atrium
    /// remembers about them. This can take many minutes.
    pub fn verify(&self, progress: impl FnMut(Progress) -> bool) -> Result<Verified> {
        let event = self.2.begin("check", "Every file", None);
        let result = self.read_all(progress);
        let mut event = event;
        if let Ok(found) = &result {
            event.detail("files", found.files);
            event.detail("damaged", found.damaged.len());
        }
        event.end(result)
    }
    fn read_all(&self, mut progress: impl FnMut(Progress) -> bool) -> Result<Verified> {
        let root = &self.1;
        let _guard = library::lock(root)?;
        let mut jobs = Vec::new();
        let mut list = |place, sql: &str| -> Result<()> {
            let mut find = self.0.prepare(sql)?;
            let mut rows = find.query([])?;
            while let Some(row) = rows.next()? {
                let digest: String = row.get(0)?;
                let path = match place {
                    "archives" => stored(root, &digest)?.map(|(path, _)| path),
                    "backups" => Some(root.join("backups").join(&digest)),
                    _ => Some(object(root, &digest, false)?),
                };
                let bytes = match &path {
                    Some(path) if place == "backups" => path.metadata().map_or(0, |m| m.len()),
                    _ => row.get(2)?,
                };
                jobs.push(Job {
                    place,
                    name: row.get(1)?,
                    path,
                    digest,
                    bytes,
                    linked: false,
                });
            }
            Ok(())
        };
        // A hard disk has the files of one mod beside each other.
        list(
            "blobs",
            "SELECT digest,MIN(display_path),MAX(bytes) FROM variant_files GROUP BY digest ORDER BY MIN(rowid)",
        )?;
        // What a tool made or another manager had never had an archive.
        list(
            "archives",
            "SELECT digest,filename,bytes FROM archives WHERE variant_id NOT LIKE 'made-%' AND variant_id NOT LIKE 'folder-%'",
        )?;
        list(
            "backups",
            "SELECT DISTINCT original,path,0 FROM managed_files WHERE original!=digest",
        )?;
        let mut folders = vec![root.clone()];
        let folder = self.0.query_row("SELECT folder FROM deployment", [], |r| {
            r.get::<_, String>(0)
        });
        if let Ok(folder) = folder {
            let folder = PathBuf::from(folder);
            let mut find = self.0.prepare("SELECT path,digest FROM managed_files")?;
            let rows = find.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
            let files: Vec<(String, String)> = rows.collect::<rusqlite::Result<_>>()?;
            let blobs = jobs.iter().filter(|job| job.place == "blobs");
            let blobs: HashSet<_> = blobs.map(|job| job.digest.clone()).collect();
            let look = |(path, digest): &(String, String)| {
                let file = folder.join(path);
                let linked =
                    blobs.contains(digest) && is_linked(&file, &object(root, digest, false)?);
                let bytes = file.metadata().map_or(0, |meta| meta.len());
                Ok((file, linked, bytes))
            };
            let looked = threads::look(&files, look, "Finding every file", &mut progress)?;
            for ((name, digest), (file, linked, bytes)) in files.into_iter().zip(looked) {
                jobs.push(Job {
                    place: "game",
                    name,
                    path: Some(file),
                    digest,
                    bytes,
                    linked,
                });
            }
            folders.push(folder);
        }

        let (linked, jobs): (Vec<_>, Vec<_>) = jobs.into_iter().partition(|job| job.linked);
        let bytes = jobs.iter().map(|job| job.bytes).sum();
        let jobs: Vec<_> = jobs.into_iter().map(|job| (job, OnceLock::new())).collect();
        let read = |shared: &Shared, (job, held): &(Job, OnceLock<Option<String>>)| {
            let found = job.path.as_ref().map(|path| digest_of(path, shared));
            let _ = held.set(found.transpose()?.flatten());
            shared.add(OPENING);
            Ok(())
        };
        let total = bytes + jobs.len() as u64 * OPENING;
        let most = at_once(&folders);
        Shared::default().each(
            most,
            &jobs,
            read,
            "Reading every file",
            total,
            &mut progress,
        )?;

        let mut found = Verified {
            files: (jobs.len() + linked.len()) as u64,
            bytes,
            ..Verified::default()
        };
        let mut users = self.0.prepare(
            "SELECT DISTINCT v.name||' '||v.version FROM variants v
             LEFT JOIN archives a ON a.variant_id=v.id LEFT JOIN variant_files f ON f.variant_id=v.id
             WHERE a.digest=?1 OR f.digest=?1 ORDER BY 1",
        )?;
        let good = |(job, held): &(Job, OnceLock<Option<String>>)| {
            held.get().and_then(Option::as_ref) == Some(&job.digest)
        };
        let (_, bad): (Vec<_>, Vec<_>) = jobs.into_iter().partition(good);
        let mut bad: Vec<_> = bad.into_iter().map(|(job, _)| job).collect();
        // These hold what the library has.
        let blobs = bad.iter().filter(|job| job.place == "blobs");
        let blobs: HashSet<_> = blobs.map(|job| job.digest.clone()).collect();
        bad.extend(linked.into_iter().filter(|job| blobs.contains(&job.digest)));
        for job in &bad {
            let mods = users.query_map([&job.digest], |r| r.get(0))?;
            found.damaged.push(Damage {
                place: job.place,
                name: job.name.clone(),
                missing: !job.path.as_ref().is_some_and(|path| path.exists()),
                mods: mods.collect::<rusqlite::Result<_>>()?,
            });
        }
        forget(&self.2, bad.into_iter().filter_map(|job| job.path));
        Ok(found)
    }
}

/// A file that `verify` reads.
struct Job {
    place: &'static str,
    name: String,
    path: Option<PathBuf>,
    digest: String,
    bytes: u64,
    /// It is another name of the file in the library, so that one reading is enough for both.
    linked: bool,
}

/// Says what a launch check found in plain words, and what solves it.
fn from_check(check: Check, skse: bool) -> Problem {
    let title = match check.label.as_str() {
        "Skyrim version" => "Skyrim is between two versions",
        "Game folder" => "Atrium can’t find Skyrim",
        "Runtime" => "The version of Skyrim is unknown",
        "SKSE" if skse => "SKSE is for another Skyrim",
        "SKSE" => "SKSE is not installed",
        "Recovery" => "The last deploy was interrupted",
        "Plugins" => "The load order can’t be read",
        "Files" => "The library lost files of a mod",
        "More issues" => "Skyrim has more problems",
        other => other,
    };
    let title = title.to_owned();
    let (key, files, mods) = match check.found {
        Some(found) => (found.code.to_owned(), found.files, found.mods),
        None => (check.label, Vec::new(), Vec::new()),
    };
    let fix = match key.as_str() {
        "path_too_long" | "skse_version" | "skse_32_bit" | "skse_damaged" | "archive_format" => {
            Some("disable")
        }
        _ => None,
    };
    let page = match key.as_str() {
        "SKSE" | "skse_missing" | "skse_scripts" => Some(SKSE),
        "address_library" => Some(ADDRESS_LIBRARY),
        "plugin_newer" => Some(NEWER_PLUGINS),
        _ => None,
    };
    Problem {
        key,
        level: check.level,
        title,
        text: check.detail,
        files,
        // Without a mod, the file is in the game folder.
        fix: fix.filter(|_| !mods.is_empty()),
        page,
        mods,
        ..Problem::default()
    }
}

pub(crate) fn winner(file: &crate::preview::PreviewFile) -> &Provider {
    let mut all = file.providers.iter();
    all.find(|p| p.variant_id == file.winner_id)
        .unwrap_or(&file.providers[0])
}

fn about_mods<'a>(
    key: &str,
    title: &str,
    text: &str,
    ids: impl IntoIterator<Item = &'a String>,
    analysis: &Analysis,
) -> Option<Problem> {
    let mods: Vec<_> = ids.into_iter().take(MOST).cloned().collect();
    let label = |id: &String| analysis.labels.get(id).unwrap_or(id).clone();
    let names: Vec<_> = mods.iter().take(5).map(label).collect();
    let more = match mods.len().saturating_sub(names.len()) {
        0 => String::new(),
        more => format!(" and {more} more"),
    };
    (!mods.is_empty()).then(|| Problem {
        key: key.into(),
        level: "hint",
        title: title.into(),
        text: format!("{}{more}: {text}", names.join(", ")),
        mods: mods.clone(),
        ..Problem::default()
    })
}

/// Mods that are on although Skyrim gets no file from them.
fn idle_mods(analysis: &Analysis) -> Option<Problem> {
    let used: HashSet<_> = analysis.files.iter().map(|file| &file.winner_id).collect();
    let idle = analysis.order.iter().filter(|id| !used.contains(id));
    let text = "Other mods replace all of their files, or this profile leaves them out. Disable them if that is what you want.";
    let problem = about_mods("IDLE_MODS", "Mods without effect", text, idle, analysis);
    problem.map(|problem| Problem {
        fix: Some("disable"),
        ..problem
    })
}

/// Keys that somebody changed in the game, if a mod has a file for them too. Skyrim writes its own
/// beside its program, but at each start the one in Data counts.
fn lost_keys(analysis: &Analysis, game: &Path) -> Option<Problem> {
    let own = digest(&game.join("ControlMap_Custom.txt"))?;
    let mut files = analysis.files.iter();
    let file = files.find(|file| file.key == "controlmap_custom.txt")?;
    if winner(file).digest == own {
        return None;
    }
    let brought = analysis.files.iter().flat_map(|file| &file.providers);
    let is_all = brought
        .filter(|one| one.variant_id == file.winner_id)
        .count()
        == 1;
    let text = "You changed keys in the game, but this mod brings a file with its own. Skyrim uses that one at each start.";
    let more = match is_all {
        true => "Turn the mod off to keep yours.",
        false => "It brings other files too, so look on its page how to leave out this one.",
    };
    Some(Problem {
        key: "LOST_KEYS".into(),
        level: "warning",
        title: "Your keys in the game are reset at each start".into(),
        text: format!("{text} {more}"),
        files: vec![file.path.clone()],
        mods: vec![file.winner_id.clone()],
        fix: is_all.then_some("disable"),
        ..Problem::default()
    })
}

fn folder_problems(game: &str, places: &Places) -> Vec<Problem> {
    let mut all = Vec::new();
    let parts = |path: &str| fold(&path.replace('\\', "/"));
    if parts(game)
        .split('/')
        .any(|part| part.starts_with("program files"))
    {
        all.push(Problem {
            key: "PROGRAM_FILES".into(),
            level: "hint",
            title: "Skyrim is in Program Files".into(),
            text: "Windows protects this folder, so that tools and mods can fail to write there. Move Skyrim to another Steam library if that happens.".into(),
            ..Problem::default()
        });
    }
    let documents = places
        .documents
        .as_ref()
        .map(|path| parts(&path.to_string_lossy()));
    if documents.is_some_and(|path| path.split('/').any(|part| part.starts_with("onedrive"))) {
        all.push(Problem {
            key: "ONEDRIVE".into(),
            level: "warning",
            title: "OneDrive keeps your saves".into(),
            text: "Skyrim writes its saves and settings to a folder that OneDrive synchronises. It can lock or replace them while you play. Turn off the backup of Documents in OneDrive.".into(),
            ..Problem::default()
        });
    }
    all
}

/// Files that say who gives people their shape in the game, or changes meshes there. Ours is the
/// first.
pub(crate) const SHAPES: [&str; 9] = [
    "skse/plugins/atriumlooks.dll",
    "skse/plugins/obody.dll",
    "skse/plugins/autobodyae.dll",
    "skse/plugins/skee64.dll",
    "skse/plugins/skee64.ini",
    "skse/plugins/skee64_custom.ini",
    "skse/plugins/autoslide.dll",
    "skse/plugins/autoslide.ini",
    // Moves cloth, so it takes other versions of some outfits.
    "skse/plugins/hdtsmp64.dll",
];

/// A digest of everything that a kind of tool works with: what mods have for each path with the one
/// that wins, and the plugins that are on. None if its output does not depend on mods, or if there
/// is nothing for it. What tools themselves made is left out as if it were off, so the files below
/// it count. Only the results in `counted` stay.
fn inputs<'a>(
    kind: &str,
    files: impl Iterator<Item = (&'a str, &'a [Provider], &'a Provider)>,
    plugins: &[String],
    counted: &[String],
) -> Option<String> {
    let animations = |key: &str| {
        key.starts_with("meshes/actors/")
            || key.starts_with("nemesis_engine/")
            || key.starts_with("pandora_engine/")
    };
    let takes: &dyn Fn(&str) -> bool = match kind {
        "pandora" | "nemesis" | "fnis" => &animations,
        "bodyslide" => &|key| key.starts_with("calientetools/bodyslide/slider"),
        "dyndolod" | "texgen" | "xlodgen" | "synthesis" | "wryebash" => {
            &|key| at_top(key, &PLUGINS)
        }
        "pgpatcher" => &|key| key.starts_with("meshes/") || key.starts_with("textures/"),
        "clothing" => &clothing::reads,
        // It compares the meshes of mods with those that it can build.
        "outfits" => &|key| {
            key.starts_with("calientetools/bodyslide/")
                || key.starts_with("meshes/")
                || SHAPES.contains(&key)
                || at_top(key, &[".bsa"]) && !key.ends_with(" - textures.bsa")
        },
        "looks" => &looks::reads,
        _ => return None,
    };
    let counts =
        |file: &&Provider| !file.variant_id.starts_with(MADE) || counted.contains(&file.variant_id);
    let mut hash = Sha256::new();
    let mut any = false;
    let (mut gone, mut archives) = (HashSet::new(), HashSet::new());
    for (key, all, winner) in files.filter(|(key, ..)| takes(key)) {
        let left = Some(winner).filter(counts);
        let Some(file) = left.or_else(|| all.iter().rfind(counts)) else {
            gone.insert(key);
            continue;
        };
        if at_top(key, &[".bsa"]) {
            archives.insert(key);
        }
        // It only looks which meshes there are, and a new build of the outfits changes them all.
        let only_name = kind == "clothing" && key.starts_with("meshes/");
        let digest = if only_name { "" } else { &file.digest };
        hash.update(format!("{key}\n{digest}\n"));
        // It can give the skin of a mod that loses too.
        if kind == "looks" && looks::is_skin(key) {
            for one in all.iter().filter(counts) {
                hash.update(format!("{}\n", one.digest));
            }
        }
        any = true;
    }
    if kind == "outfits" {
        // With our own shapes it builds the plain body, whatever is in them.
        if gone.contains(SHAPES[0]) {
            hash.update(SHAPES[0]);
        }
        // Without its plugin, nobody sees an archive, and the last one wins.
        let of_archive = |key: &&String| {
            let name = key.rsplit_once('.').map_or("", |(name, _)| name);
            archives.contains(&*format!("{name}.bsa"))
        };
        let plugins: Vec<_> = plugins.iter().filter(of_archive).map(|k| &**k).collect();
        hash.update(plugins.join("\n"));
    }
    if takes("a.esp") {
        let left = plugins.iter().filter(|key| !gone.contains(key.as_str()));
        hash.update(left.map(String::as_str).collect::<Vec<_>>().join("\n"));
    }
    any.then(|| hex(hash))
}

pub(crate) struct Basis {
    winners: Winners,
    /// The keys of the plugins that are on.
    plugins: Vec<String>,
}

impl Store {
    /// What tools can work with in a profile as it is saved.
    pub(crate) fn basis(&self, profile: &str) -> Result<Basis> {
        let policy = priority::read(&self.0, profile)?;
        let order = priority::resolve(&self.0, &read_rows(&self.0, profile)?, &policy.rules)?;
        let winners = Winners::read(&self.0, &self.1, &order.order, &policy)?;
        let lines = self.saved_lines(profile)?.into_iter();
        let lines = lines.filter(|line| line.enabled).map(|line| line.key());
        Ok(Basis {
            winners,
            plugins: lines.collect(),
        })
    }
    /// The digest of what a kind of tool works with.
    pub(crate) fn reads(&self, basis: &Basis, kind: &str, profile: &str) -> Result<Option<String>> {
        let counted = self.counted(kind, profile)?;
        let files = basis.winners.all();
        Ok(inputs(kind, files, &basis.plugins, &counted))
    }

    /// Which known tool a program is, and what it is about to work with.
    pub(crate) fn tool_inputs(
        &self,
        program: &Path,
        profile: &str,
    ) -> Result<(Option<&'static str>, Option<String>)> {
        let Some(kind) = kind_of(program) else {
            return Ok((None, None));
        };
        let reads = self.reads(&self.basis(profile)?, kind, profile)?;
        Ok((Some(kind), reads))
    }

    /// The results of other tools that a kind of tool works with. DynDOLOD needs an hour, so new
    /// clothes are no reason for it.
    fn counted(&self, kind: &str, profile: &str) -> Result<Vec<String>> {
        let of: &[&str] = match kind {
            "pgpatcher" => &["outfits"],
            "clothing" => &["synthesis", "outfits"],
            "looks" => &["synthesis", "outfits", "clothing"],
            _ => &[],
        };
        let rows = read_rows(&self.0, profile)?;
        let made = of
            .iter()
            .map(|kind| match OWN.iter().find(|own| own.kind == *kind) {
                Some(own) => {
                    let last = self.last_made(&rows, own.subject)?;
                    Ok(last.map(|(_, row)| row.variant_id))
                }
                None => Ok(self.output_of(profile, kind)?.map(|(id, _)| id)),
            });
        let made = made.collect::<Result<Vec<_>>>()?;
        Ok(made.into_iter().flatten().collect())
    }
}
