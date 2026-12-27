use super::{check_path, plain_path};

fn key(raw: &str) -> String {
    check_path(raw, false)
        .unwrap_or_else(|| panic!("rejected {raw:?}"))
        .1
}

fn assert_rejected(paths: &[&str]) {
    for raw in paths {
        assert!(check_path(raw, false).is_none(), "accepted {raw:?}");
    }
}

#[test]
fn accepts_nested_names_and_preserves_casing() {
    let expected = (
        "Data/Textures/Armor.DDS".to_string(),
        "data/textures/armor.dds".to_string(),
    );
    assert_eq!(
        check_path("Data\\Textures/Armor.DDS", false),
        Some(expected)
    );
    for raw in [
        "meshes/.hidden",
        "a..b/c.txt",
        "Console/common.txt",
        "COM10.txt",
        "My~Mod.esp",
        "LongerName~1.esp",
        "backup~1.json",
        "\u{BD} scale.esp",
        "\u{65E5}\u{672C}/x.txt",
    ] {
        assert_eq!(
            check_path(raw, false).map(|paths| paths.0).as_deref(),
            Some(raw)
        );
    }
}

#[test]
fn directory_separator_is_optional_and_single() {
    let expected = Some(("Data/Meshes".to_string(), "data/meshes".to_string()));
    for raw in ["Data/Meshes", "Data/Meshes/", "Data\\Meshes\\"] {
        assert_eq!(check_path(raw, true), expected);
    }
    for raw in ["", "/", "\\", "Data//", "Data/\\", "/Data/"] {
        assert!(check_path(raw, true).is_none(), "accepted {raw:?}");
    }
    assert_rejected(&["Data/", "Data\\"]);
}

#[test]
fn equivalent_names_share_a_key() {
    assert_eq!(key("Data\\Meshes\\A.NIF"), key("data/meshes/a.nif"));
    assert_eq!(key("Caf\u{E9}.txt"), key("CAFE\u{301}.txt"));
    assert_eq!(key("\u{FF21}\u{212A}.txt"), key("ak.txt"));
    assert_eq!(key("\u{39F}\u{3A3}"), key("\u{3BF}\u{3C2}"));
    assert_eq!(key("\u{3BF}\u{3C3}"), key("\u{3BF}\u{3C2}"));
    assert_eq!(key("stra\u{DF}e"), key("STRA\u{1E9E}E"));
    assert_ne!(key("a.txt"), key("b.txt"));
    let decomposed = check_path("Cafe\u{301}.txt", false).unwrap();
    assert_eq!(decomposed.0, "Cafe\u{301}.txt");
}

#[test]
fn rejects_escaping_and_malformed_paths() {
    assert_rejected(&[
        "",
        ".",
        "..",
        "../x",
        "..\\x",
        "a/../b",
        "a/./b",
        "a/..",
        "/abs",
        "\\abs",
        "C:\\x",
        "C:/x",
        "C:x",
        "\\\\server\\share\\x",
        "//server/share",
        "\\\\?\\C:\\x",
        "a//b",
        "a\\\\b",
        "a/\\b",
        "a\0b",
        "a\nb",
        "a\u{7F}b",
        "a\u{85}b",
        "file.txt:stream",
        "file::$DATA",
        "a.",
        "a ",
        "a./b",
        "a /b",
        "a\u{A0}",
    ]);
    for c in "<>:\"|?*".chars() {
        assert!(
            check_path(&format!("a{c}b"), false).is_none(),
            "accepted {c:?}"
        );
    }
}

#[test]
fn rejects_device_names_and_short_aliases() {
    assert_rejected(&[
        "CON",
        "con.txt",
        "a/NUL",
        "nul.tar.gz",
        "AUX .txt",
        "PRN/x",
        "COM1",
        "LPT9.log",
        "COM\u{B9}",
        "lpt\u{B2}.txt",
        "COM\u{B3}.x",
        "CONIN$",
        "conout$",
        "PROGRA~1",
        "TEXTUR~1.DDS",
        "a/foo~12.esp",
        "SKYRIM\u{FF5E}1",
    ]);
}

#[test]
fn rejects_disguised_paths() {
    assert_rejected(&[
        "\u{FF0E}\u{FF0E}/x",
        "\u{2025}/x",
        "a\u{FF0F}b",
        "a\u{FF3C}b",
        "a\u{2215}b",
        "a\u{2105}b",
        "C\u{FF1A}x",
        "\u{FF23}ON",
        "a\u{202E}b",
        "a\u{200B}b",
        "a<\u{338}b",
    ]);
}

#[test]
fn shows_windows_folders_the_way_people_write_them() {
    for (stored, shown) in [
        (r"\\?\C:\Games\Data", r"C:\Games\Data"),
        (r"\\?\UNC\server\share\Loot.exe", r"\\server\share\Loot.exe"),
        (r"\\?\Volume{1}\Games", r"\\?\Volume{1}\Games"),
        (r"C:\Games", r"C:\Games"),
        ("/Users/me/Data", "/Users/me/Data"),
    ] {
        assert_eq!(plain_path(stored), shown);
    }
}

#[test]
fn enforces_length_limits() {
    assert!(check_path(&vec!["a"; 64].join("/"), false).is_some());
    assert!(check_path(&vec!["a"; 65].join("/"), false).is_none());
    assert!(check_path(&"a".repeat(255), false).is_some());
    assert!(check_path(&"a".repeat(256), false).is_none());
    assert!(check_path(&"\u{1F600}".repeat(127), false).is_some());
    assert!(check_path(&"\u{1F600}".repeat(128), false).is_none());
    let longest = vec!["a".repeat(204); 5].join("/");
    assert_eq!(longest.len(), 1024);
    assert!(check_path(&longest, false).is_some());
    assert!(check_path(&format!("{longest}/"), true).is_some());
    assert!(check_path(&format!("{longest}a"), false).is_none());
}
