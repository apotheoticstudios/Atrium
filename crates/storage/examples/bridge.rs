// Test-only JSON transport. Reopen the database for every UI action.
use atrium_storage::{Action, Inspect, Metadata, Store};
use serde::Deserialize;
use serde_json::json;
use std::{fs::File, io::Write, path::PathBuf};
use zip::{write::SimpleFileOptions, ZipWriter};

#[derive(Deserialize)]
#[serde(untagged)]
enum Request {
    Action(Action),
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
