use atrium_storage::{Action, Failure, Store, Workspace};
use serde_json::{json, Value};
use std::{
    env, fs,
    path::PathBuf,
    sync::atomic::{AtomicUsize, Ordering},
};

struct Db(PathBuf);
impl Db {
    fn new() -> Self {
        static SEQ: AtomicUsize = AtomicUsize::new(0);
        let dir = env::temp_dir().join(format!(
            "atrium-test-{}-{}",
            std::process::id(),
            SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&dir).unwrap();
        Self(dir)
    }
    fn open(&self) -> Store {
        Store::open_sample(&self.0.join("test.db")).unwrap()
    }
}
impl Drop for Db {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}
fn send(store: &mut Store, request: Value) -> Result<Workspace, Failure> {
    store.execute(serde_json::from_value::<Action>(request).unwrap())
}
#[test]
fn restart_preserves_clone_order_pin_and_preferences() {
    let db = Db::new();
    let mut s = db.open();
    let initial = s.execute(Action::Load).unwrap();
    let cloned = send(
        &mut s,
        json!({"type":"create","name":"  Snow test ","source":{"id":"north","revision":1}}),
    )
    .unwrap();
    let id = cloned.selected_id.unwrap();
    assert_eq!(cloned.profiles[2].name, "Snow test");
    assert_eq!(cloned.profiles[2].rows, initial.profiles[0].rows);
    let mut rows = cloned.profiles[2].rows.clone();
    rows[0].variant_id = "sky-1".into();
    rows[0].enabled = false;
    rows.swap(0, 1);
    send(
        &mut s,
        json!({"type":"save","target":{"id":id,"revision":1},"rows":rows}),
    )
    .unwrap();
    let after = send(&mut s, json!({"type":"compact","value":true})).unwrap();
    drop(s);
    let mut reopened = db.open();
    let actual = reopened.execute(Action::Load).unwrap();
    assert_eq!(actual, after);
    assert_eq!(actual.profiles[0], initial.profiles[0]);
    assert_eq!(actual.profiles[2].rows, rows);
    assert_eq!(actual.profiles[2].revision, 2);
    assert_eq!(actual.selected_id.as_deref(), Some(id.as_str()));
    assert!(actual.compact);
    let encoded = serde_json::to_value(actual).unwrap();
    assert_eq!(encoded["profiles"][2]["rows"][1]["variantId"], "sky-1");
    assert_eq!(encoded["selectedId"], id);
}
#[test]
fn stale_and_invalid_mutations_are_atomic() {
    let db = Db::new();
    let mut a = db.open();
    let mut b = db.open();
    let original = json!({"id":"north","revision":1});
    let view = send(
        &mut b,
        json!({"type":"rename","target":original,"name":"Nord"}),
    )
    .unwrap();
    for (command, code) in [
        (
            json!({"type":"create","name":"Clone","source":original}),
            "STALE_PROFILE",
        ),
        (
            json!({"type":"save","target":original,"rows":[]}),
            "STALE_PROFILE",
        ),
        (json!({"type":"delete","target":original}), "STALE_PROFILE"),
        (json!({"type":"create","name":"noRD"}), "NAME_TAKEN"),
        (json!({"type":"create","name":" "}), "INVALID_NAME"),
        (json!({"type":"select","id":"absent"}), "STALE_PROFILE"),
        (
            json!({"type":"save","target":{"id":"north","revision":2},"rows":[{"variantId":"sky-1","enabled":false},{"variantId":"sky-2","enabled":true}]}),
            "DUPLICATE_MOD",
        ),
        (
            json!({"type":"save","target":{"id":"north","revision":2},"rows":[{"variantId":"missing","enabled":true}]}),
            "UNKNOWN_VARIANT",
        ),
    ] {
        assert_eq!(send(&mut a, command).unwrap_err().code, code);
        assert_eq!(a.execute(Action::Load).unwrap(), view);
    }
}
#[test]
fn delete_last_profile_does_not_reseed_or_delete_library() {
    let db = Db::new();
    let mut s = db.open();
    let before = send(&mut s, json!({"type":"select","id":"light"})).unwrap();
    assert_eq!(before.selected_id.as_deref(), Some("light"));
    let single = send(
        &mut s,
        json!({"type":"delete","target":{"id":"light","revision":1}}),
    )
    .unwrap();
    assert_eq!(single.selected_id.as_deref(), Some("north"));
    send(
        &mut s,
        json!({"type":"delete","target":{"id":"north","revision":1}}),
    )
    .unwrap();
    drop(s);
    let mut s = db.open();
    let empty = s.execute(Action::Load).unwrap();
    assert!(empty.profiles.is_empty() && empty.selected_id.is_none());
    assert_eq!(before.variants, empty.variants);
    let new = send(&mut s, json!({"type":"create","name":"New"})).unwrap();
    assert!(new.profiles[0].rows.is_empty());
}
