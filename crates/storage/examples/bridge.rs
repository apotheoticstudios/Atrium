// Test-only JSON transport. Reopen the database for every UI action.
use atrium_storage::{
    preview::{Analysis, FileQuery},
    requests,
    runs::Places,
    Action, Inspect, LastResult, Metadata, NexusFile, Resolution, Store, Target,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{fs::File, io::Write, path::PathBuf};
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
    },
    Files {
        inspect: String,
    },
    Remove {
        remove: String,
    },
}

/// The desktop keeps a complete result and answers these from it. Here every request brings the
/// result along or makes it again.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum Part {
    Summary,
    Files(FileQuery),
    Related(String),
}
fn answer(analysis: &Analysis, part: Part) -> Value {
    match part {
        Part::Summary => json!(analysis.summary(1)),
        Part::Files(query) => json!(analysis.page(&query)),
        Part::Related(id) => json!(analysis.related(&id)),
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
    let result = match request {
        Request::Launcher { launcher, target } => {
            use atrium_storage::launcher::LaunchAction;
            let picked = match launcher {
                LaunchAction::Import { .. } => Some(dir.join("incoming")),
                LaunchAction::Export { .. } => Some(dir.join("export")),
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
        Request::Ask { request } => {
            let picked = request.pick().map(|_| dir.join("picked"));
            let places = Places {
                documents: Some(dir.join("Documents")),
                local: Some(dir.join("AppData")),
            };
            let context = requests::Context {
                places,
                picked: picked.as_deref(),
                secrets: &[],
            };
            json!(store.answer(request, &context, |_| true))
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
            let report = store.inspect(preview, compare.then_some(folder.as_path()));
            match part {
                None => json!(report.map(|report| LastResult::default().replace(report))),
                Some(part) => json!(report.map(|r| answer(&r.analysis.unwrap(), part))),
            }
        }
        Request::Part { .. } => unreachable!("answered without a library"),
        Request::Files { inspect } => json!(store.list_files(&inspect)),
        Request::Remove { remove } => json!(store.remove_version(&remove)),
        Request::Import {
            fixture,
            details,
            nexus,
        } => {
            let path = dir.join(format!("Pines v{fixture}.0.zip"));
            if !path.exists() {
                let mut zip = ZipWriter::new(File::create_new(&path).unwrap());
                zip.start_file("Data/pine.txt", SimpleFileOptions::default())
                    .unwrap();
                write!(zip, "{fixture}").unwrap();
                zip.finish().unwrap();
            }
            let result = store.import_zip(&path, details, |_| true);
            if let (Ok(done), Some(file)) = (&result, nexus) {
                store.set_nexus_file(&done.variant_id, file).unwrap();
            }
            json!(result)
        }
    };
    println!("{result}");
}
