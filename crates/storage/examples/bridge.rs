// Test-only JSON transport. Reopen the database for every UI action.
use atrium_storage::{Action, Inspect, Metadata, Resolution, Store, Target};
use serde::Deserialize;
use serde_json::json;
use std::{fs::File, io::Write, path::PathBuf};
use zip::{write::SimpleFileOptions, ZipWriter};

#[derive(Deserialize)]
#[serde(untagged)]
enum Request {
    Action(Action),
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
    },
    Import {
        fixture: u32,
        details: Metadata,
    },
    Files {
        inspect: String,
    },
    Remove {
        remove: String,
    },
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
        Request::Preview { preview, compare } => {
            let folder = dir.join("test-data");
            if compare {
                std::fs::create_dir_all(&folder).unwrap();
            }
            json!(store.inspect(preview, compare.then_some(folder.as_path())))
        }
        Request::Files { inspect } => json!(store.list_files(&inspect)),
        Request::Remove { remove } => json!(store.remove_version(&remove)),
        Request::Import { fixture, details } => {
            let path = dir.join(format!("Pines v{fixture}.0.zip"));
            if !path.exists() {
                let mut zip = ZipWriter::new(File::create_new(&path).unwrap());
                zip.start_file("Data/pine.txt", SimpleFileOptions::default())
                    .unwrap();
                write!(zip, "{fixture}").unwrap();
                zip.finish().unwrap();
            }
            json!(store.import_zip(&path, details, |_| true))
        }
    };
    println!("{result}");
}
