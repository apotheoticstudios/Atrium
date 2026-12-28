use super::*;

const FREEZE: &str = include_str!("../../tests/fixtures/freezedump.log");
const OLD: &str = include_str!("../../tests/fixtures/threaddump-old.log");

fn dump(text: &str) -> Dump {
    read(text.as_bytes()).unwrap()
}
fn modules(dump: &Dump) -> Vec<&str> {
    let modules = dump.frames.iter().map(|frame| frame.module.as_deref());
    modules.map(|module| module.unwrap_or("-")).collect()
}

#[test]
fn a_hang() {
    let dump = dump(FREEZE);
    assert!(dump.hang);
    assert_eq!(dump.time.as_deref(), Some("2026-12-27 15:04:05"));
    assert_eq!(dump.loading, Some(true));
    assert_eq!(dump.main_thread, Some(MainThread::Waiting));
    // The marked thread, not the first one.
    let expected = [
        "ntdll.dll",
        "KERNELBASE.dll",
        "Leftover.dll",
        "SomeMod.dll",
        "SkyrimSE.exe",
    ];
    assert_eq!(modules(&dump), expected);
    assert_eq!(dump.frames[4].id, Some(21488));
    assert_eq!(dump.module.as_deref(), Some("SomeMod.dll"));
    // Cut after its heading.
    let (heading, _) = FREEZE.split_once("TIME:").unwrap();
    assert!(self::dump(heading).hang);
}

#[test]
fn whether_it_waits_or_runs() {
    let work = |text: &str| {
        dump(&FREEZE.replace(
            "20 ms over 8 s (waiting: likely on a lock, another thread or the GPU)",
            text,
        ))
        .main_thread
    };
    assert_eq!(
        work("7900 ms over 8 s (running code: a long or endless loop)"),
        Some(MainThread::Running)
    );
    // Version 1.28 only writes the numbers.
    assert_eq!(work("7900 ms over 8 s"), Some(MainThread::Running));
    assert_eq!(work("20 ms over 8 s"), Some(MainThread::Waiting));
    assert_eq!(work("unavailable"), None);
    let calm = FREEZE.replace(
        "save load in progress, loading menu open",
        "no, loading menu closed",
    );
    assert_eq!(dump(&calm).loading, Some(false));
}

#[test]
fn a_dump_without_a_marked_thread() {
    let dump = dump(OLD);
    assert!(!dump.hang);
    assert_eq!((dump.loading, dump.main_thread), (None, None));
    assert_eq!(modules(&dump), ["SkyrimSE.exe", "ntdll.dll"]);
    assert_eq!(dump.module, None);
    // The heading names the thread.
    let named = FREEZE.replace(" [MAIN THREAD]", "");
    assert_eq!(self::dump(&named).module.as_deref(), Some("SomeMod.dll"));
    // Only a leftover in memory.
    let scan = FREEZE.replace("SomeMod.dll", "dxgi.dll");
    assert_eq!(self::dump(&scan).module.as_deref(), Some("Leftover.dll"));
}

#[test]
fn a_crash_is_no_dump() {
    assert_eq!(
        read(include_bytes!("../../tests/fixtures/crash-logger.log")),
        None
    );
    assert_eq!(read(b""), None);
}
