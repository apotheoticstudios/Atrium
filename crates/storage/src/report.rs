//! A report about a problem that the user can give to somebody who helps.
//!
//! It is made of chosen facts and never of whole folders: no saves, no memory dumps, no command
//! lines and no names of files outside the mods. Then `Cleaner` takes out names, folders and keys
//! that still got in. The user sees every part before it is saved, and Atrium sends it nowhere.
use crate::{
    events::EventQuery,
    health::Problem,
    library,
    logs::{self, format_utc, Level, Query, Source},
    path_key::plain_path,
    runs::Places,
    Failure, Inspect, Result, Store, Target,
};
use atrium_traces::clean::{Cleaner, Private};
use serde::{Deserialize, Serialize};
use std::{fmt::Write as _, fs::File, io::Write, path::Path};
use zip::{write::SimpleFileOptions, ZipWriter};

/// Lines of Atrium's log, and events.
const MOST_LINES: usize = 300;
const MOST_EVENTS: usize = 60;

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct Part {
    /// The name of its file.
    pub name: String,
    pub text: String,
}

fn variable(names: [&str; 2]) -> Option<String> {
    let mut values = names.iter().filter_map(|name| std::env::var(name).ok());
    values.find(|value| !value.is_empty())
}

impl Store {
    /// Puts a report together. `run` is the one that it is about, or None for the last start of
    /// Skyrim. `secrets` are keys that must never be in it.
    pub fn report(
        &mut self,
        target: &Target,
        places: &Places,
        run: Option<i64>,
        secrets: &[&str],
    ) -> Result<Vec<Part>> {
        let problems = self.problems(target, places, &mut |_| true)?;
        let run = match run {
            Some(run) => Some(run),
            None => {
                let query = EventQuery {
                    kinds: vec!["game".into()],
                    profile_id: Some(target.id.clone()),
                    limit: 1,
                    ..EventQuery::default()
                };
                self.2.list(&query)?.pop().map(|event| event.id)
            }
        };
        let request = Inspect {
            target: target.clone(),
            draft: None,
        };
        let analysis = self.inspect(request, None)?.analysis.unwrap_or_default();
        let mut parts = vec![
            ("summary.txt".to_owned(), self.summary(&problems)?),
            ("mods.txt".to_owned(), self.mod_list(target)?),
        ];
        let plugins = {
            let _guard = library::lock(&self.1)?;
            self.load_order(&target.id, &analysis)?
        };
        let mut text = String::new();
        for plugin in &plugins {
            let index = plugin.index.as_deref().unwrap_or("off");
            let missing = match plugin.missing.is_empty() {
                true => String::new(),
                false => format!("  lacks {}", plugin.missing.join(", ")),
            };
            let _ = writeln!(text, "{index:<8}{}{missing}", plugin.name);
        }
        parts.push(("plugins.txt".into(), text));
        let mut text = String::new();
        for (file, settings) in self.ini_settings(target)? {
            let _ = writeln!(text, "{file}");
            for setting in settings {
                let value = setting.value.unwrap_or_default();
                let _ = writeln!(text, "  [{}] {}={value}", setting.section, setting.key);
            }
        }
        parts.push(("settings.txt".into(), text));
        if let Some(run) = run {
            parts.extend(self.about_run(run)?);
        }
        parts.push(("events.txt".into(), self.event_list(target)?));
        parts.push(("atrium.txt".into(), self.log_lines()));

        // Skyrim's crash loggers write the name of the character.
        let saves = self
            .saves(target, &analysis)
            .unwrap_or_default()
            .into_iter();
        let names = saves
            .filter_map(|save| Some(save.details?.character))
            .collect();
        let cleaner = self.cleaner(secrets, names)?;
        let parts = parts
            .into_iter()
            .filter(|(_, text)| !text.trim().is_empty());
        Ok(parts
            .map(|(name, text)| Part {
                name: cleaner.clean(&name),
                text: cleaner.clean(&text),
            })
            .collect())
    }
    /// Knows the folders and the user of this PC. `names` are other private ones.
    pub(crate) fn cleaner(&self, secrets: &[&str], mut names: Vec<String>) -> Result<Cleaner> {
        names.extend(variable(["USERNAME", "USER"]));
        names.extend(variable(["COMPUTERNAME", "HOSTNAME"]));
        let names: Vec<_> = names.iter().map(String::as_str).collect();
        let home = variable(["USERPROFILE", "HOME"]);
        let game = self
            .selected_game()?
            .map(|game| plain_path(&game.folder))
            .unwrap_or_default();
        let library = plain_path(&self.1.to_string_lossy());
        Ok(Cleaner::new(&Private {
            secrets,
            home: home.as_deref(),
            names: &names,
            folders: &[(&library, "<library>"), (&game, "<game>")],
        }))
    }

    fn summary(&self, problems: &[Problem]) -> Result<String> {
        let mut text = format!(
            "Atrium {} on {} {}\n",
            env!("CARGO_PKG_VERSION"),
            std::env::consts::OS,
            std::env::consts::ARCH
        );
        if let Some(game) = self.selected_game()? {
            let runtime = game.runtime.as_deref().unwrap_or("unknown");
            let skse = if game.skse {
                "with SKSE"
            } else {
                "without SKSE"
            };
            let _ = writeln!(text, "Skyrim {runtime} from {}, {skse}", game.source);
        }
        for problem in problems {
            let _ = writeln!(
                text,
                "\n{}: {}\n  {}",
                problem.level, problem.title, problem.text
            );
            for file in problem.files.iter().take(20) {
                let _ = writeln!(text, "  {file}");
            }
        }
        Ok(text)
    }

    fn mod_list(&self, target: &Target) -> Result<String> {
        let mut find = self.0.prepare(
            "SELECT p.enabled,v.name,v.version,n.mod_id,n.file_id FROM profile_mods p
             JOIN variants v ON v.id=p.variant_id LEFT JOIN nexus_files n ON n.variant_id=v.id
             WHERE p.profile_id=?1 ORDER BY p.position",
        )?;
        let mut rows = find.query([&target.id])?;
        let mut text = String::new();
        while let Some(row) = rows.next()? {
            let on = if row.get(0)? { "on " } else { "off" };
            let (name, version): (String, String) = (row.get(1)?, row.get(2)?);
            let _ = write!(text, "{on} {name} {version}");
            if let Some(id) = row.get::<_, Option<i64>>(3)? {
                let _ = write!(text, "  nexusmods.com/skyrimspecialedition/mods/{id}");
            }
            text.push('\n');
        }
        Ok(text)
    }

    fn about_run(&self, id: i64) -> Result<Vec<(String, String)>> {
        let report = self.run_report(id)?;
        let event = &report.event;
        let detail = |name: &str| {
            event
                .details
                .get(name)
                .map(|v| v.to_string())
                .unwrap_or_default()
        };
        let mut text = format!(
            "{} at {}\nverdict {} said {} exit code {} {}\n",
            event.subject,
            format_utc(event.started),
            detail("verdict"),
            detail("said"),
            detail("code"),
            detail("meaning")
        );
        for cause in &report.causes {
            let state = match (cause.old, cause.changed) {
                (true, _) => " (the last good run had this too)",
                (_, true) => " (new since the last good run)",
                _ => "",
            };
            let _ = writeln!(text, "{:?}: {}{state}", cause.certainty, cause.text);
        }
        for finding in report
            .findings
            .iter()
            .filter(|finding| finding.kind == "skse")
        {
            let _ = writeln!(text, "SKSE: {}", finding.data);
        }
        if let Some(since) = &report.since {
            let changes = serde_json::to_string_pretty(since).unwrap_or_default();
            let _ = writeln!(text, "\nChanges since the last good run: {changes}");
        }
        for event in &report.between {
            let _ = writeln!(
                text,
                "{} {} {}",
                format_utc(event.started),
                event.kind,
                event.subject
            );
        }
        let files = self.2.files(id, "", 0, 500)?;
        let _ = writeln!(text, "\n{} files changed during this run", files.total);
        for change in files.files {
            let _ = writeln!(text, "{:?} {}", change.kind, change.path);
        }
        let mut parts = vec![("run.txt".to_owned(), text)];
        for finding in report
            .findings
            .iter()
            .filter(|finding| finding.kind == "crash")
        {
            if let Ok(text) = self.run_text(id, &finding.file) {
                let name = finding.file.rsplit('/').next().unwrap_or("crash.log");
                // These are the player and their character.
                let private =
                    |line: &&str| !["00000014", "00000007"].iter().any(|id| line.contains(id));
                let text = text.lines().filter(private).collect::<Vec<_>>().join("\n");
                parts.push((name.to_owned(), text));
            }
        }
        Ok(parts)
    }

    fn event_list(&self, target: &Target) -> Result<String> {
        let query = EventQuery {
            limit: MOST_EVENTS,
            ..EventQuery::default()
        };
        let mut text = String::new();
        for event in self.2.list(&query)? {
            // Other profiles are nobody's business.
            if event.profile_id.as_ref().is_some_and(|id| *id != target.id) {
                continue;
            }
            let outcome = event.outcome.as_deref().unwrap_or("runs");
            let failure = event.failure.as_deref().unwrap_or_default();
            let _ = writeln!(
                text,
                "{} {:<8} {} {outcome}, {} files {failure}",
                format_utc(event.started),
                event.kind,
                event.subject,
                event.files
            );
        }
        Ok(text)
    }

    fn log_lines(&self) -> String {
        let query = Query {
            sources: vec![Source::Atrium, Source::Loot, Source::Tools],
            levels: vec![Level::Warning, Level::Error],
            limit: MOST_LINES,
            ..Query::default()
        };
        let folder = self.catalogue();
        let folder = folder.parent().unwrap_or(&folder);
        let mut text = String::new();
        for entry in logs::read(folder, None, &query).entries {
            let time = format_utc(entry.time);
            let _ = writeln!(text, "{time} {:?} {}", entry.level, entry.message);
        }
        text
    }
}

/// Writes a report as a ZIP that does not exist yet.
pub fn save(parts: &[Part], dest: &Path) -> Result<()> {
    let folder = dest.parent().unwrap_or(dest);
    let file = tempfile::Builder::new()
        .prefix(".atrium-")
        .tempfile_in(folder)?;
    let mut zip = ZipWriter::new(file);
    for part in parts {
        let name = part.name.replace(['/', '\\', ':'], "_");
        let failed = |error: zip::result::ZipError| Failure::from(std::io::Error::from(error));
        zip.start_file(name, SimpleFileOptions::default())
            .map_err(failed)?;
        zip.write_all(part.text.as_bytes())?;
    }
    let file: tempfile::NamedTempFile<File> = zip.finish().map_err(std::io::Error::from)?;
    file.as_file().sync_all()?;
    file.persist_noclobber(dest).map_err(|error| error.error)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        ini::IniSetting,
        plugins::tests::{plugin, World},
        runs::Verdict,
    };
    use std::{fs, io::Read};

    #[test]
    fn a_report_has_the_facts_and_nothing_private() {
        let mut world = World::new();
        world.choose_game(&[("Data/Skyrim.esm", &plugin(1, &[]))]);
        world.add("Oak", &[("Oak.esp", &plugin(0, &["Gone.esm"]))]);
        let dir = world.dir.path().to_owned();
        let documents = dir.join("Documents");
        let places = Places {
            documents: Some(documents.clone()),
            local: None,
            ..Places::default()
        };
        let target = world.target();
        let change = crate::handover::IniChange {
            file: "Skyrim.ini".into(),
            section: "General".into(),
            key: "sKey".into(),
            value: Some("made-up-secret".into()),
        };
        world.store.set_ini(&target, &[change]).unwrap();
        let settings = world.store.ini_settings(&target).unwrap();
        let expected = IniSetting {
            section: "General".into(),
            key: "sKey".into(),
            value: Some("made-up-secret".into()),
        };
        assert_eq!(settings, [("Skyrim.ini".to_owned(), vec![expected])]);

        let game = dir.join("Skyrim Special Edition/SkyrimSE.exe");
        let run = world
            .store
            .begin_run(true, "Skyrim", &game, Some(&target), &places)
            .unwrap();
        let logs = documents.join("My Games/Skyrim Special Edition/SKSE");
        fs::create_dir_all(&logs).unwrap();
        let home = variable(["USERPROFILE", "HOME"]).unwrap();
        let crash = format!(
            "Skyrim SSE v1.6.1170\nCrashLoggerSSE v1-15-0-0 Jan  1 2026 00:00:00\n\n\
             Unhandled exception \"EXCEPTION_ACCESS_VIOLATION\" at 0x7FF600000001 Oak.dll+0000001\n\n\
             PROBABLE CALL STACK:\n\t[0] 0x7FF600000001 Oak.dll+0000001\n\n\
             REGISTERS:\n\tRAX 0x1 (Character*) \"Brunhilde\" [00000014]\n\tRBX {home}/x\n"
        );
        fs::write(logs.join("crash-2026-12-28-10-00-00.log"), crash).unwrap();
        let run = world.store.finish_run(run, None).unwrap();
        world
            .store
            .set_verdict(run.id, Some(Verdict::Crashed))
            .unwrap();

        let parts = world
            .store
            .report(&target, &places, None, &["made-up-secret"])
            .unwrap();
        let names: Vec<_> = parts.iter().map(|part| part.name.as_str()).collect();
        let wanted = [
            "summary.txt",
            "mods.txt",
            "plugins.txt",
            "settings.txt",
            "run.txt",
        ];
        assert_eq!(names[..5], wanted);
        assert!(
            names.contains(&"crash-2026-12-28-10-00-00.log"),
            "{names:?}"
        );
        let all: String = parts.iter().map(|part| part.text.as_str()).collect();
        for fact in [
            "on  Oak 1",
            "Gone.esm",
            "Oak.dll+0000001",
            "sKey=<secret>",
            "blocked: ",
        ] {
            assert!(all.contains(fact), "{fact} is not in {all}");
        }
        for private in ["made-up-secret", "Brunhilde", &home, dir.to_str().unwrap()] {
            assert!(!all.contains(private), "{private} is in {all}");
        }

        let file = dir.join("report.zip");
        save(&parts, &file).unwrap();
        assert_eq!(save(&parts, &file).unwrap_err().code, "IO");
        let mut zip = zip::ZipArchive::new(File::open(&file).unwrap()).unwrap();
        let mut text = String::new();
        zip.by_name("mods.txt")
            .unwrap()
            .read_to_string(&mut text)
            .unwrap();
        assert_eq!(text, "on  Oak 1\n");
    }
}
