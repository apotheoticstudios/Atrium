// Test-only JSON transport. Reopen the database for every UI action.
use atrium_storage::{
    collections::{Job, Load, RunAction, Runs, Wanted},
    installer::Package,
    preview::{Analysis, FileQuery},
    requests,
    runs::Places,
    Action, Inspect, LastResult, Metadata, NexusFile, Resolution, Store, Target,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    fs::File,
    io::Write,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};
use zip::{write::SimpleFileOptions, ZipWriter};

#[derive(Deserialize)]
#[serde(untagged)]
enum Request {
    Action(Action),
    Ask {
        request: requests::Request,
    },
    Launcher {
        launcher: atrium_storage::launcher::LaunchAction,
        target: Option<Target>,
    },
    Deploy {
        deployment: DeploymentRequest,
    },
    Preview {
        preview: Inspect,
        #[serde(default)]
        compare: bool,
        part: Option<Part>,
    },
    Part {
        analysis: Analysis,
        part: Part,
    },
    Import {
        fixture: u32,
        details: Metadata,
        nexus: Option<NexusFile>,
        /// What the ZIP has in place of pine.txt.
        #[serde(default)]
        files: Vec<(String, Vec<u8>)>,
        /// The page of another site that it came from.
        page: Option<String>,
    },
    /// Pretends that Skyrim or a tool ran.
    Run {
        run: FakeRun,
        target: Option<Target>,
    },
    /// Adds a collection with this collection.json. Its bundled mods have only pine.txt.
    Collect {
        collection: Value,
        page: Option<(String, u32)>,
    },
    /// Installs one of its mods from the ZIP with this number.
    InstallCollected {
        collected: String,
        position: usize,
        fixture: u32,
    },
    /// Lets the installations of collections go on, the way the desktop does it.
    Drive {
        drive: Value,
    },
    Files {
        inspect: String,
    },
    Saves {
        saves: Target,
    },
    Remove {
        remove: String,
    },
    /// Brings the folders with names up to date and answers with the changed files.
    Tidy {
        tidy: (),
    },
}

/// Runs for an hour, writes these files and ends with this code. Without one, it still runs.
#[derive(Deserialize)]
struct FakeRun {
    game: bool,
    subject: String,
    program: PathBuf,
    files: Vec<(PathBuf, String)>,
    code: Option<u32>,
}
fn run(store: &Store, dir: &Path, places: &Places, run: FakeRun, target: Option<&Target>) -> Value {
    let program = dir.join(run.program);
    let running = store.begin_run(run.game, &run.subject, &program, target, places);
    for (path, text) in run.files {
        let path = dir.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let at = SystemTime::now();
    let process = atrium_run::Process {
        pid: 7,
        path: program,
        started: at - Duration::from_secs(3600),
        ended: Some(at),
        code: run.code,
        real: true,
        source: atrium_run::Source::Run,
    };
    let started = atrium_run::Process {
        ended: None,
        code: None,
        ..process.clone()
    };
    let outcome = atrium_run::Outcome {
        end: atrium_run::End::Ended(process.clone()),
        at,
        processes: vec![process],
        complete: true,
    };
    json!(running.and_then(|mut running| {
        running.saw(&store.events(), &atrium_run::Event::Started(started));
        match run.code {
            Some(_) => store.finish_run(running, Some(&outcome)).map(Some),
            None => Ok(None),
        }
    }))
}

/// The running installations, which are between the requests of a test in its own hands.
#[derive(Deserialize)]
struct Drive {
    runs: Runs,
    action: Option<RunAction>,
    /// The one that the page puts into its profiles.
    finish: Option<i64>,
    loads: Vec<Load>,
    premium: Option<bool>,
}
/// Installs what it can and answers with the rest of the work. A file is the ZIP with its number.
fn drive(store: &mut Store, dir: &Path, drive: Drive) -> Result<Value, atrium_storage::Failure> {
    let mut runs = drive.runs;
    if let Some(action) = drive.action {
        runs.act(store, action)?;
    }
    let mut workspace = None;
    if let Some(id) = drive.finish {
        let used = store.finish_install(id);
        runs.finished(id, used.as_ref().map(drop).map_err(Clone::clone));
        workspace = Some(used?.workspace);
    }
    let mut jobs = Vec::new();
    loop {
        let mut installs = Vec::new();
        for job in runs.next(store, &drive.loads, drive.premium) {
            match job {
                Job::Install { .. } => installs.push(job),
                _ => jobs.push(job),
            }
        }
        if installs.is_empty() {
            break;
        }
        for job in installs {
            let Job::Install {
                id,
                collection,
                position,
                file,
            } = job
            else {
                unreachable!("only these are in the list")
            };
            let archive = file.map(|file| {
                let Wanted::File { file_id, .. } = file else {
                    unreachable!("a mod comes from a file")
                };
                (Package::open(&pines(dir, file_id), |_| true).unwrap(), None)
            });
            let done = store.install_collected(&collection, position, archive, |_| true);
            runs.done(id, Some(position), done.map(drop));
        }
    }
    let state = runs.state();
    Ok(json!({ "runs": runs, "state": state, "jobs": jobs, "workspace": workspace }))
}

/// The desktop keeps a complete result and answers these from it. Here every request brings the
/// result along or makes it again.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum Part {
    Summary,
    Files(FileQuery),
    Related(String),
    /// The same for the files in archives.
    Archives(Option<FileQuery>),
}
fn answer(analysis: &Analysis, part: Part) -> Value {
    match part {
        Part::Summary => json!(analysis.summary(1)),
        Part::Files(query) => json!(analysis.page(&query)),
        Part::Related(id) => json!(analysis.related(&id)),
        Part::Archives(None) => json!(analysis.summary(1)),
        Part::Archives(Some(query)) => json!(analysis.page(&query)),
    }
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
enum DeploymentRequest {
    Status,
    Choose,
    Preview {
        target: Option<Target>,
    },
    Apply {
        id: String,
    },
    Resolve {
        id: String,
        path: Option<String>,
        action: Resolution,
    },
    Recover {
        id: String,
    },
    Forget,
}

/// A ZIP that has only pine.txt, with this number in it.
fn pines(dir: &Path, fixture: u32) -> PathBuf {
    let path = dir.join(format!("Pines v{fixture}.0.zip"));
    if !path.exists() {
        zip(
            &path,
            &[("Data/pine.txt".into(), fixture.to_string().into())],
        );
    }
    path
}
fn zip(path: &Path, files: &[(String, Vec<u8>)]) {
    let mut zip = ZipWriter::new(File::create(path).unwrap());
    for (name, content) in files {
        zip.start_file(name, SimpleFileOptions::default()).unwrap();
        zip.write_all(content).unwrap();
    }
    zip.finish().unwrap();
}

fn main() {
    let request: Request = serde_json::from_reader(std::io::stdin()).unwrap();
    if let Request::Part { analysis, part } = request {
        println!("{}", json!({ "Ok": answer(&analysis, part) }));
        return;
    }
    let dir = PathBuf::from(
        std::env::args_os()
            .nth(1)
            .expect("temporary test directory"),
    );
    let mut store = if std::env::args_os().nth(2).is_some() {
        Store::open(&dir.join("library.sqlite3"))
    } else {
        Store::open_sample(&dir.join("test.sqlite3"))
    }
    .unwrap();
    let places = Places {
        documents: Some(dir.join("Documents")),
        local: Some(dir.join("AppData")),
        steam: vec![dir.join("Steam")],
        programs: Some(dir.join("Atrium Tools")),
        // What a test wants this computer to lack.
        lacks: ["visual", "dotnet"]
            .into_iter()
            .filter(|name| dir.join(format!("no-{name}")).exists())
            .collect(),
        ..Places::default()
    };
    let result = match request {
        Request::Launcher { launcher, target } => {
            use atrium_storage::launcher::LaunchAction;
            let picked = match launcher {
                LaunchAction::Import { .. } => Some(dir.join("incoming")),
                LaunchAction::Export { .. } => Some(dir.join("export")),
                LaunchAction::AddTool { .. } | LaunchAction::FindTool { .. } => {
                    std::fs::read_to_string(dir.join("tool"))
                        .ok()
                        .map(Into::into)
                }
                _ => None,
            };
            json!(store.launcher(target, launcher, picked.as_deref()))
        }
        Request::Deploy { deployment } => match deployment {
            DeploymentRequest::Status => json!(store.deployment_state()),
            DeploymentRequest::Choose => {
                let root = dir.join("test-data");
                std::fs::create_dir_all(&root).unwrap();
                json!(store.choose_target(&root))
            }
            DeploymentRequest::Preview { target } => {
                json!(store.preview_deployment(target, |_| true))
            }
            DeploymentRequest::Apply { id } => json!(store.apply_deployment(&id, |_| true)),
            DeploymentRequest::Resolve { id, path, action } => {
                json!(store.resolve_deployment(&id, path.as_deref(), action, |_| true))
            }
            DeploymentRequest::Recover { id } => json!(store.recover_deployment(&id, |_| true)),
            DeploymentRequest::Forget => json!(store.forget_target()),
        },
        Request::Action(action) => json!(store.execute(action)),
        Request::Saves { saves: target } => {
            let request = Inspect {
                target: target.clone(),
                draft: None,
            };
            let report = store.inspect(request, None).unwrap();
            json!(store.saves(&target, &report.analysis.unwrap()))
        }
        Request::Run { run: fake, target } => run(&store, &dir, &places, fake, target.as_ref()),
        Request::Ask { request } => {
            let bring = matches!(request, requests::Request::BringOver { .. });
            let picked = (bring || request.pick().is_some()).then(|| dir.join("picked"));
            // The user always says yes to a program.
            json!(store.program_of(&request).and_then(|program| {
                let context = requests::Context {
                    places,
                    picked: picked.as_deref().or(program.as_deref()),
                    secrets: &[],
                };
                store.answer(request, &context, |_| true)
            }))
        }
        Request::Preview {
            preview,
            compare,
            part,
        } => {
            let folder = dir.join("test-data");
            if compare {
                std::fs::create_dir_all(&folder).unwrap();
            }
            let target = preview.target.clone();
            let report = store.inspect(preview, compare.then_some(folder.as_path()));
            match part {
                Some(part @ Part::Archives(_)) => {
                    let analysis = report.unwrap().analysis.unwrap();
                    let found = store.archive_files(&target, &analysis);
                    json!(found.map(|found| answer(&found, part)))
                }
                None => json!(report.map(|report| LastResult::default().replace(report))),
                Some(part) => json!(report.map(|r| answer(&r.analysis.unwrap(), part))),
            }
        }
        Request::Part { .. } => unreachable!("answered without a library"),
        Request::Collect { collection, page } => {
            let mut files = vec![("collection.json".to_owned(), collection.to_string().into())];
            for entry in collection["mods"].as_array().unwrap() {
                if let Some(folder) = entry["source"]["fileExpression"].as_str() {
                    files.push((format!("bundled/{folder}/pine.txt"), folder.into()));
                }
            }
            let path = dir.join("Collection.zip");
            zip(&path, &files);
            let page = page.as_ref().map(|(slug, revision)| (&**slug, *revision));
            json!(store.add_collection(&path, page, |_| true))
        }
        Request::InstallCollected {
            collected,
            position,
            fixture,
        } => {
            let path = pines(&dir, fixture);
            let package = Package::open(&path, |_| true).unwrap();
            json!(store.install_collected(&collected, position, Some((package, None)), |_| true))
        }
        Request::Drive { drive: work } => {
            // The numbers in it only survive on this way.
            let work = serde_json::from_value(work).unwrap();
            json!(drive(&mut store, &dir, work))
        }
        Request::Files { inspect } => json!(store.list_files(&inspect)),
        Request::Tidy { tidy: () } => {
            let mut tidy = atrium_storage::folders::Tidy::default();
            let done = store.tidy_folders(&mut tidy);
            json!(done.map(|_| tidy.edited()))
        }
        Request::Remove { remove } => json!(store.remove_version(&remove)),
        Request::Import {
            fixture,
            details,
            nexus,
            files,
            page,
        } => {
            let path = match files.as_slice() {
                [] => pines(&dir, fixture),
                files => {
                    let path = dir.join(format!("Pack v{fixture}.0.zip"));
                    zip(&path, files);
                    path
                }
            };
            let result = store.import_zip(&path, details, |_| true);
            if let (Ok(done), Some(file)) = (&result, nexus) {
                store.set_nexus_file(&done.variant_id, file).unwrap();
            }
            if let (Ok(done), Some(page)) = (&result, page) {
                store.set_page(&done.variant_id, &page).unwrap();
            }
            json!(result)
        }
    };
    println!("{result}");
}
