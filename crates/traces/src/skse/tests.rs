use super::*;

const LOG: &str = include_str!("../../tests/fixtures/skse64.log");
const LOADER: &str = include_str!("../../tests/fixtures/skse64_loader.log");
const HEAD: &str =
    "SKSE64 runtime: initialize (version = 2.0.20 01050610 01DB000000000000, os = 6.2 (9200))\n";

fn log(text: &str) -> SkseLog {
    read(text.as_bytes()).unwrap()
}
fn loader(text: &str) -> LoaderLog {
    let head = "skse64 loader 02020060 01DB000000000000 6.2 (9200)\nversion = 0001000604920000\n";
    read_loader(format!("{head}{text}\n").as_bytes()).unwrap()
}

#[test]
fn plugins_and_why_they_were_refused() {
    let log = log(LOG);
    assert_eq!(log.version.as_deref(), Some("2.2.6"));
    assert_eq!(log.game_version.as_deref(), Some("1.6.1170"));
    let states: Vec<_> = log
        .plugins
        .iter()
        .map(|p| (&*p.file, p.name.as_deref(), p.state))
        .collect();
    use PluginState::{Ignored, Loaded, Refused};
    assert_eq!(
        states,
        [
            ("Broken.dll", None, Refused),
            ("helper.dll", None, Ignored),
            ("Old.dll", Some("Old (beta)"), Refused),
            ("EngineFixes.dll", Some("EngineFixes"), Loaded),
            // Loaded, but it crashed when all of them were.
            ("Late.dll", Some("Late"), Refused),
            ("SomeMod.dll", Some("Some Mod"), Loaded),
        ]
    );
    let broken = log.plugins[0].problem.as_ref().unwrap();
    assert_eq!(
        (&*broken.written, broken.error),
        ("couldn't load plugin", Some(126))
    );
    assert!(broken
        .meaning
        .as_ref()
        .unwrap()
        .contains("DLL that it needs is missing"));
    let old = log.plugins[2].problem.as_ref().unwrap();
    assert!(old.reason.contains("before 1.6.629"));
    // SKSE writes 0 where there is no error of Windows.
    assert_eq!((old.error, old.meaning.as_ref()), (None, None));
    assert!(log.complete);
    assert_eq!((log.last, log.problem), (None, None));
}

#[test]
fn the_plugin_that_stopped_it() {
    let until = |end: &str| log(&LOG[..LOG.find(end).unwrap()]);
    let last = |end: &str| until(end).last;
    assert!(!until("plugin SomeMod.dll (").complete);
    assert_eq!(last("plugin SomeMod.dll (").as_deref(), Some("Some Mod"));
    assert_eq!(last("plugin Old.dll (").as_deref(), Some("Old.dll"));
    // After all were loaded, only their numbers are named.
    assert_eq!(
        last("plugin Late.dll (00000001 Late 01000000) crashed").as_deref(),
        Some("Late.dll")
    );
    assert_eq!(last("checking plugin Broken").as_deref(), None);
    let fatal =
        "couldn't create branch trampoline. this is fatal. skipping remainder of init process.\n";
    let log = log(&format!("{HEAD}{fatal}init complete\n"));
    assert!(log.problem.unwrap().reason.contains("no plugin was loaded"));
}

#[test]
fn the_older_form() {
    let text = format!(
        "{HEAD}checking plugin C:\\Games\\Skyrim\\Data\\SKSE\\Plugins\\Good.dll\n\
         plugin C:\\Games\\Skyrim\\Data\\SKSE\\Plugins\\Good.dll (00000001 Good 00000001) loaded correctly (handle 1)\n\
         checking plugin C:\\Games\\Skyrim\\Data\\SKSE\\Plugins\\helper.dll\n\
         plugin C:\\Games\\Skyrim\\Data\\SKSE\\Plugins\\helper.dll does not appear to be an SKSE plugin\n\
         couldn't load plugin C:\\Games\\Skyrim\\Data\\SKSE\\Plugins\\Bad.dll (Error 193)\n\
         plugin C:\\Games\\Skyrim\\Data\\SKSE\\Plugins\\New.dll (00000001 New 00000001) reported as incompatible during query (handle 0)\n"
    );
    let log = log(&text);
    assert_eq!(log.game_version.as_deref(), Some("1.5.97"));
    let files: Vec<_> = log.plugins.iter().map(|p| (&*p.file, p.state)).collect();
    use PluginState::{Loaded, Refused};
    let expected = [
        ("Good.dll", Loaded),
        ("helper.dll", Refused),
        ("Bad.dll", Refused),
        ("New.dll", Refused),
    ];
    assert_eq!(files, expected);
    assert_eq!(log.plugins[2].problem.as_ref().unwrap().error, Some(193));
}

#[test]
fn every_known_reason_is_explained() {
    // As in SKSE's source from 2.0.20 to 2.3.1.
    let reasons = [
        "couldn't load plugin",
        "crashed during postload",
        "does not appear to be an SKSE plugin",
        "no version data",
        "LE plugin cannot be used with SE",
        "reported as incompatible during load",
        "reported as incompatible during query",
        "disabled, fatal error occurred while loading plugin",
        "disabled, fatal error occurred while querying plugin",
        "disabled, fatal error occurred while checking plugin compatibility",
        "disabled, bad version data",
        "disabled, no name specified",
        "disabled, unsupported version independence method",
        "disabled, incompatible with current version of the game",
        "disabled, incompatible with current runtime version",
        "disabled, only compatible with versions earlier than 1.6.629",
        "disabled, address library needs to be updated",
        "must be recompiled for new address library",
        "disabled, requires newer script extender",
    ];
    for reason in reasons {
        let line = format!("{HEAD}plugin A.dll (00000001 A 00000001) {reason} 0 (handle 0)\n");
        let problem = log(&line).plugins.remove(0).problem.unwrap();
        assert_eq!(problem.written, reason);
        assert_ne!(problem.reason, reason);
    }
    let line = format!(
        "{HEAD}plugin A.dll (00000000  00000000) couldn't load plugin -1073741819 (handle 0)\n"
    );
    let problem = log(&line).plugins.remove(0).problem.unwrap();
    assert_eq!(
        (&*problem.written, problem.error),
        ("couldn't load plugin", Some(0xC000_0005))
    );
    // New words stay as they are.
    let line =
        format!("{HEAD}plugin A.dll (00000001 A 00000001) disabled, wrong moon 0 (handle 0)\n");
    let problem = log(&line).plugins.remove(0).problem.unwrap();
    assert_eq!(problem.reason, "disabled, wrong moon");
}

#[test]
fn the_loader() {
    let log = read_loader(LOADER.as_bytes()).unwrap();
    assert_eq!(log.version.as_deref(), Some("2.2.6"));
    assert_eq!(log.game_version.as_deref(), Some("1.6.1170"));
    assert!(log.started);
    assert_eq!(log.problem, None);
    assert_eq!(read_loader(LOG.as_bytes()), None);
    assert_eq!(read(LOADER.as_bytes()), None);
}

#[test]
fn why_the_loader_failed() {
    let problem = |text: &str| {
        let log = loader(text);
        assert!(!log.started);
        log.problem.unwrap_or_else(|| panic!("{text}"))
    };
    let rights = problem("Launching C:\\Games\\Skyrim\\SkyrimSE.exe failed (740). Please try running skse64_loader as an administrator.");
    assert_eq!(rights.error, Some(740));
    assert!(rights.meaning.unwrap().contains("administrator"));
    // Only this number is hexadecimal.
    assert_eq!(
        problem("Launching Steam failed (000002E4).").error,
        Some(740)
    );
    let refused = problem("exe open check error = 00000005\nCouldn't find SkyrimSE.exe. You have installed the loader to the wrong folder.");
    assert_eq!(refused.error, Some(5));
    let known = [
        "Couldn't find SkyrimSE.exe. You have installed the loader to the wrong folder.",
        "You have the MS Store/Gamepass version of Skyrim, which is not compatible with SKSE.",
        "The Windows Store (gamepass) version of Skyrim is not supported.",
        "The Epic Store version of Skyrim is not supported.",
        "Couldn't find SKSE64 DLL (C:\\Games\\skse64_1_6_1170.dll). Please make sure you have installed SKSE64 correctly and are running it from your Skyrim SE folder.",
        "This version of SKSE is compatible with the Steam version of the game.\nYou have the GOG version of the game. Please download the correct version from the website.",
        "You are using a newer version of Skyrim than this version of SKSE64 supports.\nRuntime: 1.7.104",
        "You are using Skyrim version 1.5.97, which is out of date and incompatible with this version of SKSE64 (2.2.6). Update to the latest version.",
        "Old SKSE DLL (C:\\Games\\skse64_1_6_1170.dll).\nPlease make sure that you have replaced all files with their new versions.",
        "Bad SKSE DLL (C:\\Games\\skse64_1_6_1170.dll).",
        "You have instructed skse64_loader to run the vanilla launcher, which cannot work. Most likely you have renamed files incorrectly.",
        "You have renamed skse64_loader and have not specified the name of the runtime.",
        "Failed to identify EXE type.",
        "Packed versions of Skyrim are not supported.",
        "CreateRemoteThread failed (5)",
        "DLL injection failed. In most cases, this is caused by an overly paranoid software firewall or antivirus package. Disabling either of these may solve the problem.",
        "Couldn't inject DLL.",
    ];
    for text in known {
        let problem = problem(text);
        assert_ne!(problem.reason, problem.written, "{text}");
    }
    // The game got in between. SKSE may still work.
    let early = loader("main thread id = 1\nlaunching\nWARNING: something has started the runtime outside of skse64_loader's control.");
    assert!(early.started && early.problem.unwrap().reason.contains("already running"));
    // Nothing went wrong until here.
    assert_eq!(loader("steam not running, launching it").problem, None);
}
