use super::*;

const PROCESSES: &str = include_str!("../../tests/fixtures/gameprocess_log.txt");

#[test]
fn starts_and_ends_of_the_game_itself() {
    let runs = game_runs(PROCESSES.as_bytes());
    let runs: Vec<_> = runs
        .iter()
        .map(|r| (r.pid, &*r.started, r.ended.as_deref(), r.code))
        .collect();
    assert_eq!(
        runs,
        [
            (
                1234,
                "2026-12-27 15:04:05",
                Some("2026-12-27 16:04:05"),
                Some(0xC000_0005)
            ),
            // Windows gave the number again, first to another program.
            (
                1234,
                "2026-12-27 18:00:00",
                Some("2026-12-27 18:30:00"),
                Some(1)
            ),
            // Steam was closed before it ended, and the next one with this number is no game.
            (1500, "2026-12-27 19:00:00", None, None),
        ]
    );
    assert_eq!(game_runs(b"[2026-12-27"), []);
}

const MANIFEST: &str = include_str!("../../tests/fixtures/appmanifest_489830.acf");

#[test]
fn state_and_files_of_the_game() {
    let manifest = manifest(MANIFEST.as_bytes()).unwrap();
    assert_eq!(manifest.build.as_deref(), Some("13189953"));
    assert_eq!(
        (manifest.updated, manifest.state),
        (Some(1_798_380_245), Some(4))
    );
    let depots: Vec<_> = manifest
        .depots
        .iter()
        .map(|d| (&*d.id, &*d.manifest))
        .collect();
    let expected = [
        ("489832", "8442952117333549665"),
        ("489831", "1234567890123456789"),
    ];
    assert_eq!(depots, expected);
}

#[test]
fn other_and_damaged_manifests() {
    let other = MANIFEST.replace("489830", "72850");
    assert_eq!(manifest(other.as_bytes()), None);
    assert_eq!(manifest(b""), None);
    assert_eq!(manifest("{".repeat(100_000).as_bytes()), None);
    // A cut one gives what it has.
    let cut = &MANIFEST[..MANIFEST.find("\"size\"").unwrap()];
    assert_eq!(manifest(cut.as_bytes()).unwrap().depots.len(), 1);
}
