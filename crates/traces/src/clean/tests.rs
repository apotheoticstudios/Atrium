use super::*;

const PRIVATE: Private = Private {
    secrets: &["k3y/With", "k3y/With+Signs=="],
    home: Some(r"C:\Users\Jane"),
    names: &["Jane", "Jane Doe", "JANE-PC", "Jo"],
    folders: &[
        (r"C:\Users\Jane\Atrium\library", "<library>"),
        (r"D:\Games", "<games>"),
        (r"D:\Games\Skyrim Special Edition\", "<game>"),
    ],
};
fn clean(text: &str) -> String {
    Cleaner::new(&PRIVATE).clean(text)
}
fn check(cases: &[(&str, &str)]) {
    for (text, expected) in cases {
        assert_eq!(clean(text), *expected, "{text}");
    }
}

#[test]
fn secrets() {
    check(&[
        ("sent k3y/With+Signs== to Nexus", "sent <secret> to Nexus"),
        ("Pastebin API Key = 0123abcd", "Pastebin API Key = <secret>"),
        (
            r#"{"apiKey":"0123 abcd","x":1}"#,
            r#"{"apiKey":<secret>,"x":1}"#,
        ),
        ("sPassword='a b c' next", "sPassword=<secret> next"),
        ("Authorization: Bearer abc.def", "Authorization: <secret>"),
        ("got eyJhbGciOi.eyJzdWIi.c2ln-_x here", "got <secret> here"),
        // A cut one.
        (r#"refresh_token: "abc"#, "refresh_token: <secret>"),
        ("unexpected token: '}'", "unexpected token: '}'"),
        (
            "nxm://skyrimspecialedition/mods/1/files/2?key=abc&expires=1&user_id=3 failed",
            "nxm://skyrimspecialedition/mods/1/files/2?<removed> failed",
        ),
        (
            r#""https://files.example.com/a.7z?md5=x""#,
            r#""https://files.example.com/a.7z?<removed>""#,
        ),
        ("really? yes", "really? yes"),
    ]);
}

#[test]
fn folders_and_names() {
    check(&[
        (r"C:\Users\Jane\Documents\x.log", r"~\Documents\x.log"),
        ("c:/users/jane/Documents/x.log", "~/Documents/x.log"),
        (r#""C:\\Users\\Jane\\Documents""#, r#""~\\Documents""#),
        (r"C:\Users\Jane", "~"),
        // Someone else.
        (r"C:\Users\Janet Smith\x.log", r"C:\Users\<name>\x.log"),
        (r"E:\Users\Bob", r"E:\Users\<name>"),
        (
            r"C:\Users\JANEDO~1\AppData\Local\Temp",
            r"C:\Users\<name>\AppData\Local\Temp",
        ),
        (r"C:\Users\Jane\Atrium\library\mods\1", r"<library>\mods\1"),
        ("D:/Games/skyrim special edition/Data", "<game>/Data"),
        (r"D:\Games\Other", r"<games>\Other"),
        (r"D:\Games2\Other", r"D:\Games2\Other"),
        (
            "Jane Doe on jane-pc: hello JANE",
            "<name> on <name>: hello <name>",
        ),
        (
            "Jane Doerr, Jane_save.ess, Janet, Maryjane and Joan",
            "<name> Doerr, <name>_save.ess, Janet, Maryjane and Joan",
        ),
        // Too short to be looked for.
        ("Jo", "Jo"),
    ]);
}

#[test]
fn accounts_and_addresses() {
    check(&[
        (
            "user 76561198000000001 logged in",
            "user <steam id> logged in",
        ),
        ("[U:1:12345] STEAM_0:1:12345", "<steam id> <steam id>"),
        (
            r"C:\Steam\userdata\12345\489830\remote",
            r"C:\Steam\userdata\<steam id>\489830\remote",
        ),
        (
            "mail someone.else+x@mail.example.com now",
            "mail <e-mail> now",
        ),
        ("jane@example.com", "<e-mail>"),
        (
            "from 192.168.1.20 and 84.12.200.7",
            "from <address> and <address>",
        ),
        (
            "http://1.2.3.4/x and 1.2.3.4:8080",
            "http://<address>/x and <address>:8080",
        ),
        (
            "[2001:db8::1]:443 fe80::1 fd00:1:2:3:4:5:6:7",
            "[<address>]:443 <address> <address>",
        ),
        (
            "2001:db8:1:2::/64 and fe80::1: no answer",
            "<address>/64 and <address> no answer",
        ),
        (
            "S-1-5-21-1111111111-222222222-3333333333-1001",
            "<account id>",
        ),
    ]);
}

#[test]
fn what_only_looks_private() {
    for text in [
        "Skyrim 1.6.1170.0, 1.5.97.0 and SKSE 2.2.6.0",
        "ApplicationVersion: 10.20.30.40",
        "SomeMod 12.10.3.0",
        "SomeMod.dll 12.0.3.4",
        "SomeMod.dll v12.0.3.4",
        "mods/SomeMod/1.5.97.1/SomeMod.dll",
        "file 1.2.3.4.5 of 300.1.1.1",
        "[15:04:05:678] at 15:04:05.123",
        "TESForm::Load std::add::fade",
        "somemod.dll@1.2.0+12345|SkyrimSE@1.6.1170+32D88A",
        "76561198 is no account, form 0x02000D62",
        "S-1-5-18",
        "Data/Users guide.txt",
        "",
    ] {
        assert_eq!(clean(text), text);
    }
}

#[test]
fn folders_as_long_as_windows_allows() {
    // Three letters are a K in any case, which makes the longest pattern.
    let path = |drive: &str| format!(r"{drive}:\{}", "k".repeat(32_764));
    let (home, library) = (path("C"), path("D"));
    let private = Private {
        home: Some(&home),
        folders: &[(&library, "<library>")],
        ..Private::default()
    };
    let cleaned = Cleaner::new(&private).clean(&format!(r"{home}\a {library}\b"));
    assert_eq!(cleaned, r"~\a <library>\b");
}

#[test]
fn works_without_private_data() {
    let cleaner = Cleaner::new(&Private::default());
    assert_eq!(cleaner.clean(r"C:\Users\Jane\x"), r"C:\Users\<name>\x");
    // Empty values must not match everywhere.
    let empty = Private {
        secrets: &[""],
        home: Some(""),
        names: &["", " "],
        folders: &[("", "<library>"), (r"\", "<game>")],
    };
    assert_eq!(Cleaner::new(&empty).clean("a b\\c"), "a b\\c");
}

#[test]
fn a_path_that_is_left_is_found() {
    for text in [
        r"in D:\Mods",
        "in d:/Mods",
        r"\\server\mods",
        "(~/Mods",
        "\"/Users/x",
        "/home/x",
    ] {
        assert!(has_path(text), "{text}");
    }
    for text in [
        "https://example.com/home/a",
        "Data/Oak.esp and/or ~5",
        "Skyrim.ini [General] sA: from a to b",
        "oak.dll+0001B2C",
        "<game>/Data/oak.dll",
    ] {
        assert!(!has_path(text), "{text}");
    }
}
