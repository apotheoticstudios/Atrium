use super::*;
use std::io::Cursor;

const PAPYRUS: &str = include_str!("../../tests/fixtures/Papyrus.0.log");

fn log(text: &str) -> Log {
    read(&mut Cursor::new(text), None).unwrap()
}
/// Level, count and text of each group.
fn groups(log: &Log) -> Vec<(Level, u64, &str)> {
    log.groups
        .iter()
        .map(|g| (g.level, g.count, &*g.text))
        .collect()
}
fn group<'a>(log: &'a Log, start: &str) -> &'a Group {
    log.groups
        .iter()
        .find(|g| g.text.starts_with(start))
        .unwrap()
}
use Level::{Error, Info, Warning};

#[test]
fn papyrus() {
    let log = log(PAPYRUS);
    assert_eq!(log.entries, 18);
    assert_eq!(log.left_out, 0);
    let call = "Cannot call Disable() on a None object, aborting function call";
    assert_eq!(
        groups(&log),
        [
            (Info, 1, "Papyrus log opened (PC-#)"),
            (Info, 1, "Update budget: #ms (Extra tasklet budget: #ms, Load screen budget: #ms)"),
            (Info, 1, "Memory page: # (min) # (max) # (max total)"),
            (Warning, 1, "Cannot open store for class \"GoneScript\", missing file?"),
            (Error, 1, "Unable to bind script SomeScript to SomeQuest (#) because their base types do not match"),
            (Warning, 1, "Property Foo on script SomeScript attached to SomeQuest (#) cannot be initialized because the script no longer contains that property"),
            (Error, 1, "File \"Some Mod.esp\" does not exist or is not currently loaded."),
            (Error, 2, call),
            (Warning, 2, "Assigning None to a non-object variable named \"::temp#\""),
            // The same words from another script.
            (Error, 1, call),
            (Error, 1, "Unable to call Play - no native object bound to the script object, or object is of incorrect type"),
            (Info, 2, "SomeMod: loaded # items in # s"),
            (Warning, 1, "Suspended stack count is over our warning threshold, dumping stacks:"),
            (Info, 1, "VM is freezing..."),
            (Info, 1, "VM is frozen"),
        ]
    );
}

#[test]
fn an_error_with_its_place_and_times() {
    let log = log(PAPYRUS);
    let call = group(&log, "Cannot call Disable");
    assert_eq!(call.first.as_deref(), Some("2026-12-27 15:05:00"));
    assert_eq!(call.last.as_deref(), Some("2026-12-27 23:59:59"));
    assert_eq!(call.script.as_deref(), Some("SomeScript"));
    assert_eq!(call.form_id.as_deref(), Some("7E012800"));
    assert_eq!(call.file, None);
    assert!(!call.harmless);
    let sample: Vec<&str> = call.sample.lines().collect();
    assert_eq!(sample.len(), 4);
    assert!(sample[0].starts_with("[12/27/2026 - 03:05:00PM] error: Cannot call"));
    assert!(sample[3].starts_with("\t[ (0A001234)].Other.Do()"));
    // Papyrus writes the names of scripts now in this and now in that case.
    assert_eq!(
        call.key,
        "cannot call disable() on a none object, aborting function call @ somescript.oninit"
    );
    // The game's own function is not where it went wrong.
    let form = group(&log, "File ");
    assert_eq!(form.script.as_deref(), Some("SomeConfig"));
    assert_eq!(form.file.as_deref(), Some("Some Mod.esp"));
}

#[test]
fn what_a_text_names() {
    let log = log(PAPYRUS);
    let script = |start: &str| group(&log, start).script.clone();
    assert_eq!(script("Cannot open store").as_deref(), Some("GoneScript"));
    assert_eq!(script("Unable to bind").as_deref(), Some("SomeScript"));
    assert_eq!(script("Property Foo").as_deref(), Some("SomeScript"));
    // "The script object" names none.
    assert_eq!(script("Unable to call Play"), None);
    assert_eq!(
        group(&log, "Unable to bind").form_id.as_deref(),
        Some("7E007E63")
    );
    let names = |line: &str| {
        let log = self::log(&format!("[15:04:05.000] [error] {line}\n"));
        let group = &log.groups[0];
        (group.file.clone(), group.form_id.clone())
    };
    let is = |file: &str, id: Option<&str>| (Some(file.to_owned()), id.map(str::to_owned));
    assert_eq!(
        names(r"cannot read C:\Games\Sky Rim\Data\a b.json: bad"),
        is(r"C:\Games\Sky Rim\Data\a b.json", None)
    );
    assert_eq!(
        names("cannot read meshes/some/chest.nif, skipped"),
        is("meshes/some/chest.nif", None)
    );
    assert_eq!(
        names("[REFR:FE00A123] in 'Some Mod.esp'"),
        is("Some Mod.esp", Some("FE00A123"))
    );
    assert_eq!(
        names("form 0x0001a2b3 (Tiny Mod.esl) is gone"),
        is("Tiny Mod.esl", Some("0001A2B3"))
    );
    assert_eq!(
        names("<Can't find Some - Patch.bsa>"),
        is("Patch.bsa", None)
    );
    assert_eq!(names("form 0x00000000 at 0x7FF6F03FD88A"), (None, None));
    assert_eq!(names("see https://example.com/help"), (None, None));
}

#[test]
fn harmless_lines_are_only_marked() {
    let log = log(PAPYRUS);
    let harmless: Vec<_> = log
        .groups
        .iter()
        .filter(|g| g.harmless)
        .map(|g| &g.text[..9])
        .collect();
    let expected = [
        "Papyrus l",
        "Update bu",
        "Memory pa",
        "Property ",
        "VM is fre",
        "VM is fro",
    ];
    assert_eq!(harmless, expected);
    // Only in a log of Papyrus.
    for time in ["15:04:05", "12/27/26 15:04:05"] {
        let log = self::log(&format!("[{time}] Loading game\n"));
        assert!(!log.groups[0].harmless);
    }
}

/// Each of the forms in which plugins and tools write a line.
#[test]
fn line_forms() {
    for (line, level, time, text) in [
        // SKSE plugins.
        (
            "[2026-12-27 15:04:05.678] [error] No file",
            Error,
            "2026-12-27 15:04:05",
            "No file",
        ),
        (
            "[2026-12-27 15:04:05.678] [SomeMod] [warning] [main.cpp:12] No file",
            Warning,
            "2026-12-27 15:04:05",
            "No file",
        ),
        (
            "[2026-12-27 15:04:05.678] [info] [31992] No file",
            Info,
            "2026-12-27 15:04:05",
            "No file",
        ),
        (
            "[15:04:05.678] [31992] [E] [main.cpp:12] No file",
            Error,
            "15:04:05",
            "No file",
        ),
        (
            "[15:04:05.678] [W]: No file",
            Warning,
            "15:04:05",
            "No file",
        ),
        (
            "15:04:05 [critical] [Loader] No file",
            Error,
            "15:04:05",
            "[Loader] No file",
        ),
        (
            "2026-12-27T15:04:05.678Z [WARN] No file",
            Warning,
            "2026-12-27 15:04:05Z",
            "No file",
        ),
        (
            r"C:\src\main.cpp(12): [error] No file",
            Error,
            "",
            "No file",
        ),
        ("[15:04:05.678] No file", Info, "15:04:05", "No file"),
        ("ERROR: No file", Error, "", "No file"),
        ("[Error] No file", Error, "", "No file"),
        // Community Shaders, Engine Fixes and Vortex.
        (
            "[2026-12-27 15:04:05.678] [error] [1234] [File.cpp:12] No file",
            Error,
            "2026-12-27 15:04:05",
            "No file",
        ),
        (
            "[2026-12-27 15:04:05.678][file.cpp      :12  ][E]: No file",
            Error,
            "2026-12-27 15:04:05",
            "No file",
        ),
        (
            "2026-12-27T15:04:05.678Z [INFO] [MAIN] No file",
            Info,
            "2026-12-27 15:04:05Z",
            "[MAIN] No file",
        ),
        (
            "12/27/26 - 15:04:05.182795 [warning] No file",
            Warning,
            "2026-12-27 15:04:05",
            "No file",
        ),
        (
            "[12/27/26 15:04:05][error](Logger.hpp:148) No file",
            Error,
            "2026-12-27 15:04:05",
            "No file",
        ),
        (
            "[2026-12-27 15-04-05.958] [ error ] No file",
            Error,
            "2026-12-27 15:04:05",
            "No file",
        ),
        (
            "[15:04:05.054 UTC+05:30] [W] [53776] No file",
            Warning,
            "15:04:05",
            "No file",
        ),
        ("[15:04:05](main.cpp): No file", Info, "15:04:05", "No file"),
        (r"src\main.cpp(12): [MESSAGE] No file", Info, "", "No file"),
        ("Critical hit: No file", Info, "", "Critical hit: No file"),
        // A number behind a name belongs to the text as well.
        (
            "[15:04:05] [E] [Loader] [12] No file",
            Error,
            "15:04:05",
            "[Loader] [#] No file",
        ),
        // ReShade.
        (
            "15:04:05:678 [12345] | ERROR | No file",
            Error,
            "15:04:05",
            "No file",
        ),
        (
            "15:04:05:678 [12345] | WARN  | No file",
            Warning,
            "15:04:05",
            "No file",
        ),
        (
            "2026-12-27T15:04:05:678 [12345] | INFO  | No file",
            Info,
            "2026-12-27 15:04:05",
            "No file",
        ),
        // LOOT and PGPatcher.
        (
            "[15:04:05.678901] [warning]: No file",
            Warning,
            "15:04:05",
            "No file",
        ),
        (
            "[2026-12-27 15:04:05.678] [critical] No file",
            Error,
            "2026-12-27 15:04:05",
            "No file",
        ),
        // xEdit, DynDOLOD and TexGen.
        ("[00:01] <Error: No file>", Error, "", "<Error: No file>"),
        ("[01:23] Warning: No file", Warning, "", "No file"),
        ("Fatal: No file", Error, "", "No file"),
        (
            "Some.esp \\ [00] <Unresolved: No file>",
            Error,
            "",
            "Some.esp \\ [#] <Unresolved: No file>",
        ),
        // Pandora and Nemesis.
        ("ERROR : No file", Error, "", "No file"),
        ("INFO : No file", Info, "", "No file"),
        (
            "[27-12-2026 15:04:05] ERROR(1001): No file",
            Error,
            "2026-12-27 15:04:05",
            "ERROR(#): No file",
        ),
        (
            "[27-12-2026 15:04:05] CRITICAL FAILURE: No file",
            Error,
            "2026-12-27 15:04:05",
            "CRITICAL FAILURE: No file",
        ),
        // BodySlide. The number is the level.
        (
            "[15:04:05][1]\tMain.cpp(10): No file",
            Error,
            "15:04:05",
            "No file",
        ),
        ("[15:04:05][2]\tNo file", Warning, "15:04:05", "No file"),
        ("[15:04:05][3]\tNo file", Info, "15:04:05", "No file"),
    ] {
        let log = log(&format!("{line}\n"));
        let group = &log.groups[0];
        let found = (
            group.level,
            group.first.as_deref().unwrap_or_default(),
            &*group.text,
        );
        assert_eq!(found, (level, time, text), "{line}");
        assert_eq!(group.sample, line);
    }
}

#[test]
fn lines_that_belong_together() {
    // An exception below its line in a log with times, and in one without.
    let timed = log("[15:04:05] [error] Failed\nSystem.Exception: x\n   at Some.Place()\n\n[15:04:06] [info] Next\n");
    assert_eq!(groups(&timed), [(Error, 1, "Failed"), (Info, 1, "Next")]);
    assert_eq!(timed.groups[0].sample.lines().count(), 3);
    let untimed =
        log("ERROR : Failed\n   at Some.Place()\nINFO : Next\nFree text\nMore free text\n");
    let expected = [
        (Error, 1, "Failed"),
        (Info, 1, "Next"),
        (Info, 1, "Free text"),
        (Info, 1, "More free text"),
    ];
    assert_eq!(groups(&untimed), expected);
    // A level that only a later line gives.
    let later = log("[15:04:05] Reading\n\tError: x\n");
    assert_eq!(later.groups[0].level, Error);
    // The same words once more, but worse.
    let worse = log("[15:04:05] [info] Same\n[15:04:06] [error] Same\n");
    assert_eq!(groups(&worse), [(Error, 2, "Same")]);
    // Without times, nothing else parts them.
    let list = log("Files:\n\tError: a\n\tError: b\n\tmore of b\n");
    assert_eq!(
        groups(&list),
        [(Info, 1, "Files:"), (Error, 1, "a"), (Error, 1, "b")]
    );
    // The mark of a UTF-8 file.
    let marked = log("\u{FEFF}[15:04:05] [error] a\n");
    assert_eq!(groups(&marked), [(Error, 1, "a")]);
    // A line with only a level has the time of the one above.
    let level = log("[15:04:05] a\nERROR: b\n");
    assert_eq!(level.groups[1].first.as_deref(), Some("15:04:05"));
}

#[test]
fn numbers_that_change() {
    for (text, expected) in [
        ("at 0x7FF6F03FD88A and 7FF6F03FD88A", "at # and #"),
        ("1.6.1170, 1,300 and 0,5", "#, # and #"),
        ("on 2026-12-27 and 7-12", "on #-#-# and #-#"),
        ("-12 of (-3.5) in a-12", "# of (#) in a-#"),
        ("took 12ms, 3.5s, 12MB", "took #ms, #s, #MB"),
        // A name stays one, whatever is in it.
        (
            "Quest01 of DLC2Main has face and 2handed",
            "Quest01 of DLC2Main has face and 2handed",
        ),
        (
            "decade deadbeef abcdef 12345678",
            "decade deadbeef abcdef #",
        ),
        ("::temp12 and temp12", "::temp# and temp12"),
        (
            "id 6f1b2c3d-abcd-4e5f-beef-0123456789ab, sha 5c545087f95f1a9b1d19bd55104d5ce2",
            "id #-#-#-#-#, sha #",
        ),
        ("Ä12 é 12 日本12", "Ä12 é # 日本12"),
        ("", ""),
    ] {
        assert_eq!(normal(text), expected);
    }
}

#[test]
fn only_what_a_run_added() {
    let old = "[15:04:05] [error] Old\n[15:04:06] [info] Same\n";
    let from = Position::of(&mut Cursor::new(old)).unwrap();
    assert_eq!(from.end, old.len() as u64);
    let read = |text: &str| read(&mut Cursor::new(text), Some(&from)).unwrap();
    let texts = |log: &Log| {
        log.groups
            .iter()
            .map(|g| g.text.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        texts(&read(&format!("{old}[16:00:00] [info] New\n"))),
        ["New"]
    );
    assert_eq!(texts(&read(old)), [""; 0]);
    // Replaced by a shorter or a longer one.
    assert_eq!(texts(&read("[16:00:00] [info] Short\n")), ["Short"]);
    let longer = "[16:00:00] [info] Other\n[16:00:01] [info] Same\n[16:00:02] [info] End\n";
    assert_eq!(texts(&read(longer)), ["Other", "Same", "End"]);
    // One that does not fit to anything.
    let mark = mark(&mut Cursor::new("a"), 10).unwrap();
    let bent = Position { end: 10, mark };
    let log = super::read(&mut Cursor::new("a"), Some(&bent)).unwrap();
    assert_eq!(log.entries, 1);
    // The position survives in a file of the caller.
    let kept: Position = serde_json::from_str(&serde_json::to_string(&from).unwrap()).unwrap();
    assert_eq!(kept, from);
}

#[test]
fn only_the_last_run_of_a_log_that_was_shortened() {
    let run = |day: u32, text: &str| format!("[#Log 2026-12-{day}]\n[15:04:05][1]\t{text}\n");
    let old = run(1, "First") + &run(2, "Second");
    let from = Position::of(&mut Cursor::new(&old)).unwrap();
    let new = run(2, "Second") + &run(3, "Third");
    let log = read(&mut Cursor::new(&new), Some(&from)).unwrap();
    assert_eq!(
        groups(&log),
        [(Info, 1, "[#Log #-#-#]"), (Error, 1, "Third")]
    );
    // Without a position, all of it is wanted.
    assert_eq!(self::log(&new).groups.len(), 3);
}

#[test]
fn limits() {
    // Errors still have room when there is no end of news.
    let mut text = String::new();
    let word = |n: usize| -> String {
        let letter = |n: usize| char::from(b'g' + (n % 16) as u8);
        [letter(n >> 12), letter(n >> 8), letter(n >> 4), letter(n)]
            .iter()
            .collect()
    };
    for n in 0..8000 {
        text += &format!(
            "[15:04:05] [info] {0}\n[15:04:05] [error] No {0}\n",
            word(n)
        );
    }
    let log = log(&text);
    assert_eq!(log.entries, 16_000);
    assert_eq!(log.groups.len(), MOST_GROUPS);
    let infos = log
        .groups
        .iter()
        .filter(|group| group.level == Info)
        .count();
    assert_eq!(infos, MOST_INFOS);
    assert_eq!(log.left_out, 16_000 - MOST_GROUPS as u64);
    // A stack without end.
    let text = format!("[15:04:05] [error] Deep\n{}", "\tframe\n".repeat(10_000));
    let deep = self::log(&text);
    assert_eq!(deep.entries, 1);
    assert!(deep.groups[0].sample.lines().count() <= MOST_LINES + 1);
    assert!(deep.groups[0].sample.ends_with("…"));
    // A line without end, and one after it.
    let text = format!(
        "[15:04:05] [error] {}\n[15:04:06] [info] Next\n",
        "é".repeat(1 << 20)
    );
    let long = self::log(&text);
    assert_eq!(long.entries, 2);
    assert!(long.groups[0].text.len() <= LONGEST_TEXT);
    assert!(long.groups[0].sample.len() <= LONGEST_SAMPLE);
    assert_eq!(long.groups[1].text, "Next");
}
