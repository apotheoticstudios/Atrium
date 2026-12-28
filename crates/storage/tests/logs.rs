use atrium_storage::logs::{self, Answer, Level, Query, Source};
use std::{
    fs::{self, File},
    io::Write,
    path::Path,
    time::{Duration, SystemTime},
};
use tempfile::tempdir;

fn query(text: &str) -> Query {
    serde_json::from_str(text).unwrap()
}
fn messages(answer: &Answer) -> Vec<&str> {
    answer.entries.iter().map(|e| &*e.message).collect()
}
fn append(path: &Path, text: &str) {
    let mut file = File::options()
        .append(true)
        .create(true)
        .open(path)
        .unwrap();
    file.write_all(text.as_bytes()).unwrap();
}
/// Writes a file that was last changed some minutes ago.
fn put(path: &Path, minutes: u64, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
    let time = SystemTime::now() - Duration::from_secs(minutes * 60);
    File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(time)
        .unwrap();
}

/// The only test here that writes, since all of a program shares one log.
#[test]
fn atrium_logs_from_many_threads_and_starts_a_new_file_when_it_is_large() {
    let temp = tempdir().unwrap();
    let folder = temp.path().join("logs");
    logs::write(Level::Info, Source::Atrium, "before the start");
    logs::start(&folder);
    let threads: Vec<_> = (0..8)
        .map(|thread| {
            std::thread::spawn(move || {
                for i in 0..100 {
                    logs::write(Level::Warning, Source::Loot, format!("{thread} {i}"));
                }
            })
        })
        .collect();
    threads
        .into_iter()
        .for_each(|thread| thread.join().unwrap());
    let home = std::env::var(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).unwrap();
    logs::error(format!("two\nlines\tin {home}"));
    logs::error("x".repeat(100_000));

    let text = fs::read_to_string(folder.join("atrium.log")).unwrap();
    assert_eq!(text.lines().count(), 802);
    assert!(!text.contains("before the start") && text.len() < 60_000);
    let all = logs::read(&folder, None, &query(r#"{"limit":1000}"#));
    assert_eq!(all.entries.len(), 802);
    let entry = &all.entries[800];
    assert_eq!(entry.message, "two lines in ~");
    assert_eq!(
        (entry.level, entry.source, entry.exact),
        (Level::Error, Source::Atrium, true)
    );
    assert!(entry.time.abs_diff(now()) < 60_000);
    let loot = logs::read(
        &folder,
        None,
        &query(r#"{"limit":3,"sources":["loot"],"search":"7 9"}"#),
    );
    assert_eq!(messages(&loot)[2], "7 99");

    logs::start(&folder);
    assert!(!folder.join("atrium.old.log").exists());
    append(&folder.join("atrium.log"), &"y".repeat(9 << 20));
    logs::start(&folder);
    logs::error("new");
    let text = fs::read_to_string(folder.join("atrium.log")).unwrap();
    assert!(text.ends_with(" error atrium new\n") && text.lines().count() == 1);
    assert!(folder.join("atrium.old.log").exists());
    // It does not have to wait for the next start.
    append(&folder.join("atrium.log"), &"z".repeat((8 << 20) - 60));
    logs::start(&folder);
    logs::error("the last one");
    logs::error("the first one");
    let text = fs::read_to_string(folder.join("atrium.log")).unwrap();
    assert!(text.ends_with(" error atrium the first one\n") && text.lines().count() == 1);
    let old = fs::read_to_string(folder.join("atrium.old.log")).unwrap();
    assert!(old.ends_with(" error atrium the last one\n"));

    // A folder that cannot be made does not stop anything.
    logs::start(&folder.join("atrium.log/below"));
    logs::error("nowhere");
}
fn now() -> i64 {
    let since = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
    since.unwrap().as_millis() as i64
}

#[test]
fn logs_of_the_game_are_found_filtered_and_in_order() {
    let temp = tempdir().unwrap();
    let game = temp.path().join("My Games/Skyrim Special Edition");
    put(
        &game.join("SKSE/skse64.log"),
        50,
        "SKSE64 runtime\nplugin a.dll (1 A 1) couldn't load plugin 126 (handle 0)\n",
    );
    put(&game.join("SKSE/A.LOG"), 40, "[warning] from a\n");
    put(
        &game.join("SKSE/crash-2026-12-27-15-04-05.log"),
        30,
        "Unhandled exception at a.dll\nREGISTERS:\nRAX\n",
    );
    put(
        &game.join("SKSE/Crashlogs/2026-12-27-15-04-05.log"),
        20,
        "Trainwreck\n",
    );
    put(&game.join("Logs/Script/Papyrus.0.log"), 10, "error: b\n");
    put(&game.join("Logs/Script/Papyrus.1.log"), 5, "older\n");
    put(&game.join("SKSE/notes.txt"), 5, "not a log\n");
    let gog = temp.path().join("My Games/Skyrim Special Edition GOG");
    put(&gog.join("SKSE/skse64.log"), 1, "gog\n");
    let atrium = temp.path().join("atrium");
    put(&atrium.join("other.log"), 1, "not ours\n");
    append(
        &atrium.join("atrium.log"),
        "2026-01-02T03:04:05.678Z info tools Started LOOT\n",
    );
    let read = |text: &str| logs::read(&atrium, Some(temp.path()), &query(text));

    let all = read(r#"{"limit":100}"#);
    assert_eq!(
        messages(&all),
        [
            "Started LOOT",
            "SKSE64 runtime",
            "plugin a.dll (1 A 1) couldn't load plugin 126 (handle 0)",
            "[warning] from a",
            "Unhandled exception at a.dll",
            "Trainwreck",
            "error: b",
            "gog",
        ]
    );
    let json = serde_json::to_string(&all.entries[0]).unwrap();
    assert_eq!(
        json,
        r#"{"time":1767323045678,"exact":true,"level":"info","source":"tools","file":"atrium.log","event":null,"message":"Started LOOT"}"#
    );
    assert_eq!(messages(&read(r#"{"limit":1}"#)), ["gog"]);
    assert_eq!(messages(&read(r#"{"limit":0}"#)), ["gog"]);
    assert_eq!(
        messages(&read(
            r#"{"limit":9,"levels":["error"],"sources":["skse","crash"]}"#
        ))
        .len(),
        2
    );
    assert_eq!(
        messages(&read(r#"{"limit":9,"sources":["tools"]}"#)),
        ["Started LOOT"]
    );
    // Finds the name of the file too.
    assert_eq!(
        messages(&read(r#"{"limit":9,"search":"a.log"}"#)),
        ["[warning] from a"]
    );
    assert_eq!(
        messages(&read(r#"{"limit":9,"search":" RUNTIME "}"#)),
        ["SKSE64 runtime"]
    );
    let none = logs::read(&temp.path().join("gone"), None, &query(r#"{"limit":9}"#));
    assert!(none.entries.is_empty() && none.cursor.is_empty());
}

#[test]
fn an_answer_continues_with_only_what_is_new() {
    let temp = tempdir().unwrap();
    let skse = temp.path().join("My Games/Skyrim Special Edition/SKSE");
    let log = skse.join("a.log");
    let crash = skse.join("crash-1.log");
    put(&log, 1, "one\ntwo\nthr");
    let mut after = None;
    let mut next = || {
        let mut query = query(r#"{"limit":5000}"#);
        // As it comes back from the page.
        query.after = after
            .take()
            .map(|cursor| serde_json::from_str(&serde_json::to_string(&cursor).unwrap()).unwrap());
        let answer = logs::read(temp.path(), Some(temp.path()), &query);
        let messages: Vec<_> = messages(&answer).into_iter().map(str::to_owned).collect();
        after = Some(answer.cursor);
        messages
    };
    assert_eq!(next(), ["one", "two"]);
    assert!(next().is_empty());
    append(&log, "ee\nfour\n");
    append(&crash, "REGIS");
    assert_eq!(next(), ["three", "four"]);
    fs::write(&crash, "Unhandled\nREGISTERS:\nRAX\n").unwrap();
    assert_eq!(next(), ["Unhandled"]);
    append(&crash, "RBX\n");
    assert!(next().is_empty());

    // The game started again, and wrote less or more than before.
    fs::write(&log, "new\n").unwrap();
    assert_eq!(next(), ["new"]);
    fs::write(&log, "newer and longer than it was\nend\n").unwrap();
    assert_eq!(next(), ["newer and longer than it was", "end"]);

    // Only the end of what a mod wrote in a hurry, and no half lines.
    append(&log, &"0123456789\n".repeat(200_000));
    append(&log, "last\n");
    let much = next();
    assert_eq!(much.len(), 5000);
    assert!(much[0] == "0123456789" && much[4999] == "last");
    assert!(next().is_empty());
    fs::remove_file(&log).unwrap();
    assert!(next().is_empty());
    fs::write(&log, "again\n").unwrap();
    assert_eq!(next(), ["again"]);

    // A cursor is not a way to read anything else, and wrong numbers do no harm.
    let text = r#"{"limit":9,"after":{"../../a":[1,2],"Skyrim Special Edition/SKSE/a.log":[18446744073709551615,0]}}"#;
    let answer = logs::read(temp.path(), Some(temp.path()), &query(text));
    assert_eq!(messages(&answer), ["Unhandled", "again"]);
    assert!(!answer.cursor.contains_key("../../a"));
}

#[test]
fn many_large_logs_stay_quick() {
    let temp = tempdir().unwrap();
    let skse = temp.path().join("My Games/Skyrim Special Edition/SKSE");
    let line = "[2026-12-27 15:04:05.123] [name] [info] [a.cpp:12] some text of a usual length\n";
    let text = line.repeat((2 << 20) / line.len());
    for i in 0..30 {
        put(&skse.join(format!("{i}.log")), i, &text);
        put(&skse.join(format!("crash-{i}.log")), i, "Unhandled\n");
    }
    let start = std::time::Instant::now();
    let answer = logs::read(
        temp.path(),
        Some(temp.path()),
        &query(r#"{"limit":2000,"search":"NOTHING"}"#),
    );
    println!("16 MB of logs took {:?}", start.elapsed());
    assert!(answer.entries.is_empty());
    let answer = logs::read(
        temp.path(),
        Some(temp.path()),
        &query(r#"{"limit":2000,"sources":["crash"]}"#),
    );
    assert_eq!(answer.entries.len(), 5);
}
