use super::*;

#[test]
fn times() {
    let time = |line: &str| time(line).map(|(time, rest)| (time.to_string(), rest.to_owned()));
    for (line, expected, rest) in [
        (
            "[12/27/2026 - 03:04:05PM] text",
            "2026-12-27 15:04:05",
            " text",
        ),
        (
            "[12/27/2026 - 12:00:01AM] text",
            "2026-12-27 00:00:01",
            " text",
        ),
        (
            "[12/27/2026 - 12:00:01PM] text",
            "2026-12-27 12:00:01",
            " text",
        ),
        (
            "[2026-12-27 15:04:05.678] [error] text",
            "2026-12-27 15:04:05",
            " [error] text",
        ),
        (
            "2026-12-27T15:04:05.678Z [INFO] text",
            "2026-12-27 15:04:05Z",
            " [INFO] text",
        ),
        (
            "[15:04:05.123456] [warning]: text",
            "15:04:05",
            " [warning]: text",
        ),
        (
            "15:04:05:678 [12345] | ERROR | text",
            "15:04:05",
            " [12345] | ERROR | text",
        ),
        ("[27-12-2026 15:04:05] text", "2026-12-27 15:04:05", " text"),
        (
            "12/27/26 - 15:04:05.182795 [info] text",
            "2026-12-27 15:04:05",
            " [info] text",
        ),
        (
            "[12/27/26 15:04:05][info] text",
            "2026-12-27 15:04:05",
            "[info] text",
        ),
        (
            "[2026-12-27 15-04-05.958] text",
            "2026-12-27 15:04:05",
            " text",
        ),
        ("[15:04:05 +05:30] text", "15:04:05", " text"),
        ("[15:04:05.054 UTC-03:00] text", "15:04:05", " text"),
        (
            "2026-12-27T15:04:05+01:00 text",
            "2026-12-27 15:04:05",
            " text",
        ),
    ] {
        assert_eq!(time(line), Some((expected.into(), rest.into())), "{line}");
    }
    for line in [
        "",
        "[",
        "[00:01] text",
        "[25:00:00] text",
        "[2026-13-27 15:04:05] text",
        "[15:04:05 text",
        "1.6.1170",
        "[1234] text",
        "15-04-05 text",
        "[12/27/2 15:04:05] text",
        "é5:04:05",
    ] {
        assert_eq!(time(line), None, "{line}");
    }
}

#[test]
fn letters() {
    assert_eq!(kept(" a\tb\u{7}c \r"), "a b c");
    assert_eq!(kept(&"é".repeat(LONGEST + 1)), "é".repeat(LONGEST));
    assert_eq!(decode("Café\r".as_bytes()), "Café");
    // Windows-1252, as old tools write it.
    assert_eq!(decode(b"Caf\xE9 \x80"), "Café €");
    // UTF-16 that was split at the byte of the line end.
    assert_eq!(decode(b"\0H\0i\0"), "Hi");
    let long = "é".repeat(LONGEST_LINE);
    assert_eq!(decode(long.as_bytes()), "é".repeat(LONGEST_LINE / 2));
    let long = format!("a{long}");
    assert_eq!(decode(long.as_bytes()).len(), LONGEST_LINE - 1);
    let wide: Vec<u8> = "\u{FEFF}Jörg"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    assert_eq!(*plain(&wide), *"Jörg".as_bytes());
    assert_eq!(*plain("\u{FEFF}Jörg".as_bytes()), *"Jörg".as_bytes());
}
