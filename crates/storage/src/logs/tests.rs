use super::*;

/// 27 December 2026, 15:04:05.
const TIME: i64 = 1_798_383_845_000;

fn log(name: &str, source: Source) -> Log {
    Log {
        key: format!("folder/{name}"),
        path: PathBuf::new(),
        source,
        modified: UNIX_EPOCH,
    }
}
/// Reads a log as if local time was UTC.
fn entries(text: &[u8], source: Source) -> Vec<Entry> {
    let mut zone = Zone::default();
    let near = TIME.div_euclid(3_600_000);
    // Three days before and after, which is all that these tests use.
    zone.shifts
        .extend((near - 72..near + 72).map(|hour| (hour, 0)));
    let log = log("a.log", source);
    let (entries, end) = parse(text, &log, TIME, TIME + DAY, &mut zone);
    assert!(end <= text.len());
    entries
}
fn times_and_levels(text: &str, source: Source) -> Vec<(i64, bool, Level)> {
    let entries = entries(text.as_bytes(), source);
    let seen = entries.iter().map(|e| (e.time - TIME, e.exact, e.level));
    seen.collect()
}

#[test]
fn dates_match_the_calendar() {
    for (time, text) in [
        (0, "1970-01-01T00:00:00.000Z"),
        (951_782_399_999, "2000-02-28T23:59:59.999Z"),
        (951_782_400_000, "2000-02-29T00:00:00.000Z"),
        (TIME, "2026-12-27T15:04:05.000Z"),
        (4_107_542_400_000, "2100-03-01T00:00:00.000Z"),
    ] {
        assert_eq!(format_utc(time), text);
    }
    // Every day of 230 years comes after the one before it.
    let mut last = days(1969, 12, 31);
    for year in 1970..2200 {
        for month in 1..=12 {
            let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
            let length = match month {
                2 => 28 + i64::from(leap),
                4 | 6 | 9 | 11 => 30,
                _ => 31,
            };
            for day in 1..=length {
                last += 1;
                assert_eq!(days(year, month, day), last);
                let text = format!("{year}-{month:02}-{day:02}T00:00:00.000Z");
                assert_eq!(format_utc(last * DAY), text);
            }
        }
    }
}

#[test]
fn papyrus_errors_keep_their_stack_trace() {
    let text = "[12/27/2026 - 03:04:05PM] Papyrus log opened (PC-64)\r\n\
        [12/27/2026 - 03:04:06PM] VM is freezing...\n\
        [12/27/2026 - 03:04:07PM] Error: Cannot call Foo() on a None object\n\
        stack:\n\
        \t[ (0A000D62)].Quest.Start() - \"Quest.psc\" Line 12\n\
        [12/27/2026 - 12:04:05AM] WARNING: Property is missing\n\
        [12/28/2026 - 12:04:05AM] warning: Next day\n";
    assert_eq!(
        times_and_levels(text, Source::Papyrus),
        [
            (0, true, Level::Info),
            (1000, true, Level::Info),
            (2000, true, Level::Error),
            (2000, false, Level::Error),
            (2000, false, Level::Error),
            // This went back in time. The order in the file counts.
            (2000, true, Level::Warning),
            (9 * 3_600_000, true, Level::Warning),
        ]
    );
    let entries = entries(text.as_bytes(), Source::Papyrus);
    assert_eq!(entries[0].message, "Papyrus log opened (PC-64)");
    assert_eq!(entries[0].file, "a.log");
}

#[test]
fn levels_come_from_the_formats_that_plugins_use() {
    for (line, level) in [
        (
            "[2026-12-27 15:04:05.123] [log] [warning] x",
            Level::Warning,
        ),
        (
            "[2026-12-27 15:04:05.123] [Name] [error] [12] [a.cpp:1] x",
            Level::Error,
        ),
        ("[15:04:05.123] [ 1234] [W] x", Level::Warning),
        ("[15:04:05.123] [ 1234] [I] An error: none", Level::Info),
        ("main.cpp(12): [critical] x", Level::Error),
        ("[main.cpp      :12  ][E]: x", Level::Error),
        ("Press [E] to open", Level::Info),
        ("ERROR: x", Level::Error),
        ("Errors found: 0", Level::Info),
        (
            "couldn't create codegen buffer. this is fatal.",
            Level::Error,
        ),
        (
            "plugin a.dll (00000001 A 00000001) loaded correctly (handle 1)",
            Level::Info,
        ),
        (
            "plugin a.dll (00000000  00000000) no version data 0 (handle 0)",
            Level::Warning,
        ),
        (
            "plugin a.dll (00000001 A 00000001) couldn't load plugin 126 (handle 0)",
            Level::Error,
        ),
        ("checking plugin a.dll", Level::Info),
        ("", Level::Info),
    ] {
        let found = times_and_levels(&format!("{line}\n"), Source::Skse);
        assert!(found.iter().all(|(_, _, found)| *found == level), "{line}");
        assert_eq!(found.len(), usize::from(!line.is_empty()));
    }
}

#[test]
fn lines_without_a_full_time_get_the_best_guess() {
    // Neither line of SKSE's own log has a time.
    assert_eq!(
        times_and_levels("one\n\n  two\n", Source::Skse),
        [(0, false, Level::Info), (0, false, Level::Info)]
    );
    // The file changed last five minutes after midnight, or Windows still shows when it was opened.
    let hour = 3_600_000;
    let midnight = TIME.div_euclid(DAY) * DAY + DAY;
    let text = "header\n[23:00:00.000] a\n  more\n23:59:59,999 b\n[00:00:01] c\n[02:00:00] d\n";
    let mut zone = Zone::default();
    zone.shifts
        .extend((-72..72).map(|near| (midnight / hour + near, 0)));
    let log = log("a.log", Source::Skse);
    let (found, _) = parse(
        text.as_bytes(),
        &log,
        midnight + 300_000,
        TIME + DAY,
        &mut zone,
    );
    let found: Vec<_> = found.iter().map(|e| (e.time - midnight, e.exact)).collect();
    assert_eq!(
        found,
        [
            (-hour, false),
            (-hour, true),
            (-hour, false),
            (-1, true),
            (1000, true),
            (2 * hour, true),
        ]
    );
    // A clock that was wrong does not keep a line at the end.
    let wrong = times_and_levels("[2099-12-27 15:04:05.123] [info] x\n", Source::Skse);
    assert_eq!(wrong, [(0, false, Level::Info)]);
}

#[test]
fn a_crash_log_ends_before_its_registers() {
    let text = "Skyrim SSE v1.6.1170\nCrashLoggerSSE v1.20.1\n\n\
        Unhandled exception \"EXCEPTION_ACCESS_VIOLATION\" at 0x7FF6\n\n\
        PROBABLE CALL STACK:\n\t[0] 0x7FF6 a.dll+0123\n\nREGISTERS:\n\tRAX 0x0\n";
    let found = times_and_levels(text, Source::Crash);
    let levels: Vec<_> = found.iter().map(|(_, _, level)| *level).collect();
    let info = Level::Info;
    assert_eq!(levels, [info, info, Level::Error, info, info]);
    let (_, end) = parse(
        text.as_bytes(),
        &log("a.log", Source::Crash),
        0,
        0,
        &mut Zone::default(),
    );
    assert!(text[end..].starts_with("REGISTERS"));
}

#[test]
fn any_bytes_are_readable() {
    let text = |bytes: &[u8]| {
        let entries = entries(bytes, Source::Skse);
        entries.into_iter().map(|e| e.message).collect::<Vec<_>>()
    };
    assert_eq!(text("Caf\u{e9}\n".as_bytes()), ["Caf\u{e9}"]);
    assert_eq!(text(b"Caf\xe9\x99\n"), ["Caf\u{e9}\u{2122}"]);
    let wide: Vec<u8> = "one\r\n[error] two\r\n"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    assert_eq!(text(&wide), ["one", "[error] two"]);
    let long = "\u{1f409}".repeat(LONGEST + 5) + "\n";
    assert_eq!(text(long.as_bytes())[0].chars().count(), LONGEST);
}

#[test]
fn damaged_logs_never_panic() {
    let samples: [(&[u8], Source); 4] = [
        (
            b"[12/27/2026 - 03:04:05PM] error: a\nstack:\n[12/27/2026 - 11:04:05AM] b\n",
            Source::Papyrus,
        ),
        (
            b"[2026-12-27 15:04:05.123] [n\xc3\xa9] [warning] a\n[15:04:05.1] [E] b\n15:04:05,999 c\n",
            Source::Skse,
        ),
        (
            b"2026-12-27T15:04:05.123Z error tools a\n2026-12-27T15:04:05.123Z info b\n",
            Source::Atrium,
        ),
        (b"Unhandled exception\n[0] a\nREGISTERS:\n", Source::Crash),
    ];
    for (sample, source) in samples {
        for end in 0..=sample.len() {
            entries(&sample[..end], source);
        }
        for at in 0..sample.len() {
            for byte in [0, b'\n', b'0', b'9', b'[', b']', b':', b' ', 0x80, 0xff] {
                let mut damaged = sample.to_vec();
                damaged[at] = byte;
                entries(&damaged, source);
            }
        }
    }
}

#[test]
fn local_time_comes_from_the_system() {
    let mut zone = Zone::default();
    let shift = zone.utc(TIME) - TIME;
    assert!(shift.abs() <= 14 * 3_600_000 && shift % (15 * 60_000) == 0);
    // SQLite goes the other way here.
    let db = Connection::open_in_memory().unwrap();
    let sql = "SELECT unixepoch(?1,'unixepoch','localtime')";
    let local: i64 = db
        .query_row(sql, [zone.utc(TIME) / 1000], |r| r.get(0))
        .unwrap();
    assert_eq!(local * 1000, TIME);
}
