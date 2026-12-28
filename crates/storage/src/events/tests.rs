use super::*;
use crate::logs::{Answer, Query};
use serde_json::json;
use std::path::PathBuf;
use tempfile::{tempdir, TempDir};

fn record() -> (TempDir, PathBuf, Events) {
    let dir = tempdir().unwrap();
    let path = dir.path().join("test.events.sqlite3");
    let events = Events::open(&path);
    (dir, path, events)
}
fn all(events: &Events) -> Vec<Event> {
    let query = r#"{"limit":1000}"#;
    events.list(&serde_json::from_str(query).unwrap()).unwrap()
}
fn outcomes(events: &Events) -> Vec<(String, Option<String>, usize)> {
    let found = all(events).into_iter();
    let mut found: Vec<_> = found.map(|e| (e.subject, e.outcome, e.files)).collect();
    found.reverse();
    found
}
fn added(path: &str, digit: char) -> FileChange {
    FileChange {
        path: path.into(),
        kind: Happened::Added,
        before: None,
        after: Some(digit.to_string().repeat(64)),
        bytes: Some(5),
        written: Some(6),
        source: Some("Oak 1".into()),
        from: None,
    }
}

#[test]
fn a_start_settles_what_the_last_one_left_open() {
    let (_dir, path, events) = record();
    for name in ["done", "undone", "waits"] {
        let event = events.begin("deploy", name, None);
        event.files(Some(name), [added("a.dds", '1')].into_iter());
        // As if the computer went off.
        std::mem::forget(event);
    }
    std::mem::forget(events.begin("import", "cut short", None));
    std::mem::forget(events.begin("game", "still runs", None));
    drop(events);

    let events = Events::open(&path);
    events.settle(|operation| match operation {
        "done" => Some(true),
        "undone" => Some(false),
        _ => None,
    });
    let outcome = |outcome: &str| Some(outcome.to_owned());
    assert_eq!(
        outcomes(&events),
        [
            ("done".into(), outcome("done"), 1),
            ("undone".into(), outcome("undone"), 0),
            ("waits".into(), outcome("stopped"), 1),
            ("cut short".into(), outcome("stopped"), 0),
            ("still runs".into(), None, 0),
        ]
    );
    // Nobody knows when they ended.
    assert!(all(&events).iter().all(|event| event.ended.is_none()));
    events.undone("waits");
    assert_eq!(outcomes(&events)[2], ("waits".into(), outcome("undone"), 0));
}

#[test]
fn only_what_happened_stays_in_the_history_of_a_file() {
    let (_dir, _, events) = record();
    let results = [
        Ok(()),
        Err(Failure::new("CANCELLED", "Stopped.")),
        Err(Failure::new("IO", "The drive is gone.")),
        Err(Failure::new("RECOVERY_REQUIRED", "Half of it is there.")),
    ];
    for (result, digit) in results.into_iter().zip('1'..) {
        let event = events.begin("deploy", &digit.to_string(), None);
        event.files(Some("x"), [added("Textures/Stone.dds", digit)].into_iter());
        assert_eq!(event.end(result.clone()).is_ok(), result.is_ok());
    }
    // One that nobody ended, for example because of a panic.
    drop(events.begin("deploy", "5", None));
    let found = all(&events);
    let outcomes: Vec<_> = found
        .iter()
        .map(|e| e.outcome.as_deref().unwrap())
        .collect();
    assert_eq!(
        outcomes,
        ["stopped", "stopped", "failed", "cancelled", "done"]
    );
    assert_eq!(found[2].failure.as_deref(), Some("IO: The drive is gone."));

    let past = events.file_history("textures\\STONE.DDS").unwrap();
    let who: Vec<_> = past
        .iter()
        .map(|past| past.event.subject.as_str())
        .collect();
    assert_eq!(who, ["4", "1"]);
    assert_eq!(past[1].change, added("Textures/Stone.dds", '1'));
    assert!(events
        .file_history("textures/other.dds")
        .unwrap()
        .is_empty());
}

#[test]
fn searches_take_every_sign_as_it_is() {
    let (_dir, _, events) = record();
    let target = Target {
        id: "p".into(),
        revision: 3,
    };
    events.add("import", "100% Oak_1", None, json!({}));
    events.add("import", "100 Oaks", None, json!({ "known": true }));
    let event = events.begin("deploy", "Default", Some(&target));
    let paths = ["a_1.dds", "ab1.dds", "b%.dds", "c\\d.dds"];
    event.files(None, paths.into_iter().map(|path| added(path, 'a')));
    let id = event.id;
    event.end(Ok(())).unwrap();

    let find = |query: Value| -> Vec<_> {
        let query = serde_json::from_value(query).unwrap();
        let found = events.list(&query).unwrap().into_iter();
        found.map(|event| event.subject).collect()
    };
    assert_eq!(find(json!({"limit":9,"search":"0% oak_"})), ["100% Oak_1"]);
    assert_eq!(find(json!({"limit":1})), ["Default"]);
    assert_eq!(find(json!({"limit":1,"before":id})), ["100 Oaks"]);
    assert_eq!(find(json!({"limit":9,"kinds":["deploy"]})), ["Default"]);
    assert_eq!(find(json!({"limit":9,"profileId":"p"})), ["Default"]);
    assert!(find(json!({"limit":9,"profileId":"q"})).is_empty());
    assert!(find(json!({"limit":9,"since":now() + 1000})).is_empty());

    let find = |search, offset, limit| {
        let found = events.files(id, search, offset, limit).unwrap();
        let paths = found.files.into_iter().map(|file| file.path);
        (paths.collect::<Vec<_>>(), found.total)
    };
    assert_eq!(find("A_1", 0, 9), (vec!["a_1.dds".into()], 1));
    assert_eq!(find("%", 0, 9), (vec!["b%.dds".into()], 1));
    assert_eq!(find("\\", 0, 9), (vec!["c\\d.dds".into()], 1));
    assert_eq!(find("", 1, 2), (vec!["ab1.dds".into(), "b%.dds".into()], 4));

    assert_eq!(events.set_note(id, " crashed in Riften ").unwrap().id, id);
    let query = json!({"limit":9,"search":"riften"});
    let query = serde_json::from_value(query).unwrap();
    assert_eq!(
        events.list(&query).unwrap()[0].note.as_deref(),
        Some("crashed in Riften")
    );
    assert_eq!(events.set_note(id, " ").unwrap().note, None);
    assert_eq!(events.set_note(99, "x").unwrap_err().code, "NO_EVENT");
}

#[test]
fn a_damaged_record_makes_room_for_a_new_one() {
    let (_dir, path, events) = record();
    events.add("import", "Oak", None, json!({}));
    drop(events);
    let journal = |end| PathBuf::from(format!("{}{end}", path.display()));
    for end in ["-wal", "-shm"] {
        let _ = fs::remove_file(journal(end));
    }
    fs::write(&path, "not a database".repeat(1000)).unwrap();
    let events = Events::open(&path);
    assert!(all(&events).is_empty() && path.with_extension("damaged").exists());
    events.add("import", "Snow", None, json!({}));
    drop(events);
    assert_eq!(all(&Events::open(&path)).len(), 1);

    // A newer Atrium has changed this one, so it stays as it is.
    let db = Connection::open(&path).unwrap();
    db.pragma_update(None, "user_version", VERSION + 1).unwrap();
    let events = Events::open(&path);
    events.add("import", "Pine", None, json!({}));
    assert_eq!(all(&events).len(), 1);
    let count = |db: &Connection| -> i64 {
        let sql = "SELECT COUNT(*) FROM events";
        db.query_row(sql, [], |r| r.get(0)).unwrap()
    };
    assert_eq!(count(&db), 1);
}

#[test]
fn old_events_go_unless_something_needs_them() {
    let (_dir, _, events) = record();
    let add = |kind, subject: &str, days: i64| {
        let event = events.begin(kind, subject, None);
        event.files(None, [added(&format!("{subject}.dds"), '1')].into_iter());
        let id = event.id;
        event.end(Ok(())).unwrap();
        let started = now() - days * 24 * 60 * 60 * 1000;
        let sql = "UPDATE events SET started=?2 WHERE id=?1";
        events.db().execute(sql, [id, started]).unwrap();
        id
    };
    let state = |event: i64| {
        let sql = "INSERT INTO states(event_id,profile_id,state) VALUES(?1,'p',x'00')";
        events.db().execute(sql, [event]).unwrap();
    };
    let left = || -> Vec<_> {
        let mut found: Vec<_> = all(&events).into_iter().map(|e| e.subject).collect();
        found.reverse();
        found
    };
    state(add("profile", "forgotten", 400));
    state(add("profile", "base", 300));
    let noted = add("deploy", "noted", 250);
    events.set_note(noted, "the last good one").unwrap();
    add("deploy", "old", 200);
    state(add("profile", "recent", 100));
    add("deploy", "new", 1);
    events.tidy();
    assert_eq!(left(), ["base", "noted", "recent", "new"]);
    let names = |events: &Events| -> i64 {
        let sql = "SELECT COUNT(*) FROM names";
        events.db().query_row(sql, [], |r| r.get(0)).unwrap()
    };
    // The label of the mod is the fifth.
    assert_eq!(names(&events), 5);

    // Someone who comes back after a year still finds the last runs, and what was before them.
    add("game", "last year", 390);
    add("deploy", "before the run", 395);
    add("deploy", "after the run", 380);
    events.tidy();
    assert_eq!(
        left(),
        [
            "base",
            "noted",
            "recent",
            "new",
            "last year",
            "after the run"
        ]
    );
}

#[test]
fn log_lines_lead_to_their_event() {
    let (dir, _, events) = record();
    // All tests of a program share one log, and only this one starts it. The events of the others
    // have small numbers.
    logs::start(dir.path());
    let sql = "INSERT INTO sqlite_sequence(name,seq) VALUES('events',1000000)";
    events.db().execute(sql, []).unwrap();
    let read = |query: Value| -> Answer {
        let query: Query = serde_json::from_value(query).unwrap();
        logs::read(dir.path(), None, &query)
    };
    let outer = events.begin("deploy", "Outer", None);
    logs::write(Level::Warning, Source::Tools, "during both");
    let inner = events.begin("import", "Inner", None);
    logs::error("#7 looks like a number");
    let (outer_id, inner_id) = (outer.id, inner.id);
    inner
        .end(Err::<(), _>(Failure::new("IO", "No space.")))
        .unwrap_err();
    logs::write(Level::Debug, Source::Atrium, "left out");
    logs::set_detailed(true);
    logs::write(Level::Debug, Source::Atrium, "a detail");
    logs::set_detailed(false);
    outer.end(Ok(())).unwrap();
    let of = |event: i64| -> Vec<_> {
        let found = read(json!({"limit":100,"event":event})).entries;
        found.into_iter().map(|e| (e.level, e.message)).collect()
    };
    let line = |level, text: &str| (level, text.to_owned());
    assert_eq!(
        of(outer_id),
        [
            line(Level::Info, "Start: deploy “Outer”"),
            line(Level::Warning, "during both"),
            line(Level::Debug, "a detail"),
            line(Level::Info, "End: done"),
        ]
    );
    assert_eq!(
        of(inner_id),
        [
            line(Level::Info, "Start: import “Inner”"),
            line(Level::Error, "#7 looks like a number"),
            line(Level::Warning, "End: failed IO: No space."),
        ]
    );
    let debug = read(json!({"limit":100,"levels":["debug"]}));
    assert_eq!(debug.entries.last().unwrap().message, "a detail");
}
