// JSON transport used solely by UI integration tests. One process per action
// deliberately exercises the database close/reopen path.
use atrium_storage::{Action, Store};
fn main() {
    let action: Action = serde_json::from_reader(std::io::stdin()).unwrap();
    let dir = std::env::args_os()
        .nth(1)
        .expect("temporary test directory");
    let mut store = Store::open(&std::path::PathBuf::from(dir).join("test.sqlite3")).unwrap();
    println!("{}", serde_json::to_string(&store.execute(action)).unwrap());
}
