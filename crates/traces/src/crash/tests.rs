use super::*;

const NEW: &str = include_str!("../../tests/fixtures/crash-logger.log");
const OLD: &str = include_str!("../../tests/fixtures/crash-logger-old.log");
const THROWN: &str = include_str!("../../tests/fixtures/crash-thrown.log");
const TRAINWRECK: &str = include_str!("../../tests/fixtures/trainwreck.log");
const FRAMEWORK: &str = include_str!("../../tests/fixtures/net-script-framework.txt");

fn crash(text: &str) -> Crash {
    read(text.as_bytes()).unwrap()
}
fn signature(text: &str) -> Signature {
    crash(text).signature().unwrap()
}
fn place(frame: &Frame) -> (&str, u32) {
    (
        frame.module.as_deref().unwrap_or("-"),
        frame.offset.unwrap_or(0),
    )
}
fn parts(objects: &[Object]) -> Vec<[&str; 5]> {
    objects
        .iter()
        .map(|o| {
            let parts = [&o.kind, &o.name, &o.form_id, &o.plugin, &o.file];
            parts.map(|part| part.as_deref().unwrap_or("-"))
        })
        .collect()
}
fn names(modules: &[Module]) -> Vec<(&str, Option<&str>)> {
    modules
        .iter()
        .map(|m| (&*m.name, m.version.as_deref()))
        .collect()
}

#[test]
fn crash_logger() {
    let crash = crash(NEW);
    assert_eq!(crash.logger, Logger::CrashLogger);
    assert_eq!(crash.logger_version.as_deref(), Some("1.29.5.0"));
    assert_eq!(crash.game_version.as_deref(), Some("1.6.1170"));
    assert_eq!(crash.time.as_deref(), Some("2026-12-27 15:04:05"));
    assert_eq!(
        crash.exception,
        Some(Exception {
            name: Some("EXCEPTION_ACCESS_VIOLATION".into()),
            address: "0x7FF6F03FD88A".into(),
            module: Some("SkyrimSE.exe".into()),
            offset: Some(0x032D88A),
            instruction: Some("mov rax, [rcx]".into()),
        })
    );
    assert_eq!(crash.thrown, None);
    let memory = crash.committed_memory.unwrap();
    assert_eq!((memory.used, memory.limit), (37.10, 38.00));
    assert!(crash.missing_masters.is_empty());
    assert!(crash.complete);
}

#[test]
fn frames_of_the_thread_that_crashed() {
    let frames = crash(NEW).frames;
    assert_eq!(
        frames.iter().map(place).collect::<Vec<_>>(),
        [
            ("SkyrimSE.exe", 0x032D88A),
            ("SomeMod.dll", 0x0012345),
            ("SkyrimSE.exe", 0x0330000),
            ("KERNEL32.DLL", 0x0017374),
            ("SkyrimSE.exe", 0x0340000),
            ("-", 0),
            // A plus sign can be a part of the name.
            ("libthing++-6.dll", 0x000ABCD),
            ("Other.dll", 0x0000010),
        ]
    );
    let probable: Vec<_> = frames.iter().map(|frame| frame.probable).collect();
    assert_eq!(
        probable,
        [true, true, true, true, true, false, false, false]
    );
    // The ID stands behind the place, or at the end of the line if names are known.
    assert_eq!(
        (frames[0].id, frames[0].id_offset),
        (Some(21488), Some(0x3A))
    );
    assert_eq!(
        (frames[2].id, frames[2].id_offset),
        (Some(21600), Some(0x1F0))
    );
    assert_eq!(frames[1].id, None);
    assert_eq!(
        frames[1].detail.as_deref(),
        Some("call rax | ns::Fn(int)/file.cpp:12")
    );
    assert_eq!(
        frames[2].detail.as_deref(),
        Some("call rbx | TESForm::Load")
    );
    assert_eq!(frames[4].detail, None);
    let nowhere = frames[5].detail.as_deref();
    assert_eq!(nowhere, Some("<no module: likely a hook trampoline>"));
}

#[test]
fn objects_and_their_plugins() {
    let objects = crash(NEW).objects;
    let script = "SkyrimScript::Internal::CodeTasklet";
    let function = "BSScript::NF_util::NativeFunctionBase";
    assert_eq!(
        parts(&objects),
        [
            // A light plugin.
            [
                "TESObjectREFR",
                "Old Chest (locked)",
                "FE012ABC",
                "Some Mod (SE).esl",
                "Some Mod (SE).esl"
            ],
            [
                "BSFadeNode",
                "chest01",
                "00012345",
                "Skyrim.esm",
                r"meshes\clutter\chest01.nif"
            ],
            ["TESQuest", "SomeQuest", "02000D62", "Other Mod.esp", "-"],
            // Made by the game while it ran.
            ["TESObjectREFR", "-", "FF0012AB", "-", "-"],
            [script, "-", "02000D62", "Other Mod.esp", "SomeScript.psc"],
            ["NiCamera", "-", "-", "-", "-"],
            [function, "Actor.StartCombat()", "-", "-", "-"],
            ["BSScript::ObjectTypeInfo", "SomeScript", "-", "-", "-"],
        ]
    );
    assert!(objects[4].text.contains("].SomeScript.OnInit() - "));
    // Not even if a damaged list has such a place.
    let damaged = crash(&NEW.replace("[0A]", "[FF]"));
    assert!(damaged.plugins.iter().any(|plugin| plugin.index == 0xFF));
    assert_eq!(damaged.objects[3].plugin, None);
}

#[test]
fn objects_of_other_versions() {
    let read = |line: &str| parts(&[object(line)])[0].map(str::to_owned);
    // Versions 1.24 and 1.25 put the file in quotes.
    let chest = r#"(TESObjectREFR*) "Old Chest" [0x00012345] ("Some Mod.esp")"#;
    assert_eq!(
        read(chest),
        [
            "TESObjectREFR",
            "Old Chest",
            "00012345",
            "-",
            "Some Mod.esp"
        ]
    );
    let unnamed = r#"(TESObjectREFR*) [0x00012345] ("Skyrim.esm")"#;
    assert_eq!(
        read(unnamed),
        ["TESObjectREFR", "-", "00012345", "-", "Skyrim.esm"]
    );
    let shape = r#"(hkpSimpleShapePhantom*) ("Weapons\Bow\Arrow.nif")"#;
    assert_eq!(
        read(shape),
        [
            "hkpSimpleShapePhantom",
            "-",
            "-",
            "-",
            r"Weapons\Bow\Arrow.nif"
        ]
    );
    assert_eq!(read("(void*"), ["(void", "-", "-", "-", "-"]);
    assert_eq!(read(""), ["-"; 5]);
}

#[test]
fn models_and_missing_files() {
    let crash = crash(NEW);
    let models: Vec<_> = crash.models.iter().map(|m| (&*m.path, m.loading)).collect();
    assert_eq!(
        models,
        [
            (r"meshes\clutter\chest01.nif", true),
            (r"meshes\clutter\chest02.nif", true),
            (r"meshes\clutter\barrel[a].nif", false),
        ]
    );
    assert_eq!(
        crash.missing_files,
        [
            r"textures\some mod\chest.dds",
            r"textures\some mod\chest_n.dds"
        ]
    );
    // Version 1.26.
    let short = "Skyrim SSE v1.6.1170\nRECENT MODEL REQUESTS (this thread, newest first):\n\tmeshes\\a.nif\n";
    let models = super::read(short.as_bytes()).unwrap().models;
    assert_eq!(
        (&*models[0].path, models[0].loading),
        (r"meshes\a.nif", false)
    );
}

#[test]
fn modules_and_plugins() {
    let crash = crash(NEW);
    let modules = [
        ("SkyrimSE.exe", None),
        ("SomeMod.dll", None),
        ("KERNEL32.DLL", None),
    ];
    assert_eq!(names(&crash.modules), modules);
    assert_eq!(
        names(&crash.skse_plugins),
        [
            ("EngineFixes.dll", Some("7.0.19")),
            ("Old Style.dll", Some("1.2.3.0")),
            ("SomeMod.dll", Some("1.2.0")),
            ("Unversioned.dll", None),
        ]
    );
    let plugins: Vec<_> = crash
        .plugins
        .iter()
        .map(|p| (p.light, p.index, &*p.name))
        .collect();
    assert_eq!(
        plugins,
        [
            (false, 0, "Skyrim.esm"),
            (false, 1, "Update.esm"),
            (false, 2, "Other Mod.esp"),
            (false, 0x0A, "Late Mod.esp"),
            (true, 0, "First.esl"),
            (true, 0x012, "Some Mod (SE).esl"),
        ]
    );
}

#[test]
fn older_crash_logger_without_a_list_of_objects() {
    let crash = crash(OLD);
    assert_eq!(crash.logger_version.as_deref(), Some("1.11.1.0"));
    assert_eq!(crash.time, None);
    assert!(crash.complete);
    assert!(crash.frames.iter().all(|frame| frame.probable));
    assert_eq!(crash.frames[1].id, Some(104651));
    assert_eq!(
        parts(&crash.objects),
        [
            [
                "PlayerCharacter",
                "Prisoner",
                "00000014",
                "Skyrim.esm",
                "Patches.esp"
            ],
            ["TESObjectCELL", "-", "0000B493", "Skyrim.esm", "Cells.esp"],
        ]
    );
}

#[test]
fn more_objects_in_memory_than_are_kept() {
    let mut text = String::from("Skyrim SSE v1.5.97\nSTACK:\n");
    for n in 1..=2 * MOST_FOUND {
        text += &format!("\t[RSP+{n:X}] 0x1 (TESNPC*)\n\t\tFormID: 0x{n:08X}\n");
        if n > MOST_FOUND {
            text += "\t\tName: \"Late\"\n";
        }
    }
    let objects = crash(&text).objects;
    assert_eq!(objects.len(), MOST_FOUND);
    // The next one does not lend it its name.
    let last = &objects[MOST_FOUND - 1];
    assert_eq!(
        (last.form_id.as_deref(), &last.name),
        (Some("00000080"), &None)
    );
}

#[test]
fn thrown_exception_and_missing_masters() {
    let crash = crash(THROWN);
    let thrown = crash.thrown.as_ref().unwrap();
    assert_eq!(
        thrown.kind.as_deref(),
        Some("nlohmann::json_abi_v3_11_2::detail::parse_error")
    );
    let info = thrown.info.as_deref().unwrap();
    assert!(info.starts_with("[json.exception.parse_error.101] parse error at line 3"));
    assert!(info.ends_with("expected '}' in file 'Data/SKSE/Plugins/SomeMod.json'"));
    assert_eq!(thrown.module.as_deref(), Some("SomeMod.dll"));
    // Not the exception inside of it.
    assert_eq!(
        crash.exception.unwrap().module.as_deref(),
        Some("KERNELBASE.dll")
    );
    // Only that one was thrown by code.
    let hardware = THROWN
        .replacen("C++ Exception", "EXCEPTION_ACCESS_VIOLATION", 1)
        .replacen("C++ EXCEPTION:", "ACCESS VIOLATION ANALYSIS:", 1);
    assert_eq!(self::crash(&hardware).thrown, None);
    assert!(crash.objects.is_empty());
    let missing: Vec<_> = crash
        .missing_masters
        .iter()
        .map(|m| (&*m.master, &m.needed_by[..]))
        .collect();
    assert_eq!(
        missing,
        [
            (
                "Gone.esm",
                &["Patch.esp".to_owned(), "Middle.esp".to_owned()][..]
            ),
            ("Lost.esm", &["Town.esp".to_owned()][..]),
        ]
    );
    assert!(crash.plugins.is_empty() && crash.complete);
}

#[test]
fn trainwreck() {
    let crash = crash(TRAINWRECK);
    assert_eq!(crash.logger, Logger::Trainwreck);
    assert_eq!(crash.logger_version.as_deref(), Some("1.4.0"));
    assert_eq!(crash.game_version.as_deref(), Some("1.6.1170"));
    assert_eq!(crash.frames.len(), 2);
    assert_eq!(crash.frames[0].id, Some(21488));
    assert_eq!(crash.committed_memory.unwrap().limit, 23.03);
    let modules = [
        ("SkyrimSE.exe", Some("1.6.1170.0")),
        ("SomeMod.dll", Some("1.2.3.0")),
    ];
    assert_eq!(names(&crash.modules), modules);
    let plugins = [("SomeMod.dll", Some("1.2")), ("Other.dll", None)];
    assert_eq!(names(&crash.skse_plugins), plugins);
    assert!(crash.complete);
}

#[test]
fn net_script_framework() {
    let crash = crash(FRAMEWORK);
    assert_eq!(crash.logger, Logger::NetScriptFramework);
    assert_eq!(crash.logger_version.as_deref(), Some("15"));
    assert_eq!(crash.game_version.as_deref(), Some("1.5.97"));
    assert_eq!(crash.time.as_deref(), Some("07 Dec 2026 15:04:05.013"));
    let exception = crash.exception.as_ref().unwrap();
    assert_eq!(
        (exception.name.as_ref(), exception.offset),
        (None, Some(0xD6DDDA))
    );
    assert_eq!(exception.instruction, None);
    let frames: Vec<_> = crash.frames.iter().map(place).collect();
    assert_eq!(
        frames,
        [
            ("SkyrimSE.exe", 0xD6DDDA),
            ("SomeMod.dll", 0x12345),
            ("-", 0)
        ]
    );
    assert_eq!(crash.frames[0].detail.as_deref(), Some("unk_D6DD70+6A"));
    assert_eq!(
        parts(&crash.objects),
        [
            // The plugin that changed it last comes first here.
            ["TESNPC", "Pony", "00068D5B", "Skyrim.esm", "Some Mod.esp"],
            ["BSFadeNode", "horse", "FE012ABC", "Some.esl", "Some.esl"],
            ["TESObjectREFR", "Chest", "D8841320", "Far.esp", "Far.esp"],
            ["BSFadeNode", "-", "-", "-", "-"],
        ]
    );
    // The plugins of the framework itself are none of the game.
    assert_eq!(crash.plugins.len(), 4);
    assert_eq!(names(&crash.modules).len(), 2);
    assert!(crash.complete);
    // Pasted without its first line.
    let (_, pasted) = FRAMEWORK.split_once('\n').unwrap();
    assert_eq!(self::crash(pasted).logger, Logger::NetScriptFramework);
    // A crash before the plugins were loaded.
    let early = FRAMEWORK.split("Game plugins").next().unwrap();
    assert!(self::crash(early).complete);
}

#[test]
fn names_with_a_remark_and_without_a_name() {
    let head = |line: &str| {
        crash(&format!("Skyrim SSE v1.6.1170\n{line}\n"))
            .exception
            .unwrap()
    };
    let abort = r#"Unhandled exception "STATUS_FATAL_APP_EXIT" (abort() was called) at 0x7FFC1234F19C ucrtbase.dll+007286E"#;
    assert_eq!(head(abort).name.as_deref(), Some("STATUS_FATAL_APP_EXIT"));
    assert_eq!(head(abort).module.as_deref(), Some("ucrtbase.dll"));
    let nowhere = head(r#"Unhandled exception "EXCEPTION_ACCESS_VIOLATION" at 0x000000000000"#);
    assert_eq!((nowhere.module, nowhere.instruction), (None, None));
    let unnamed = head("Unhandled exception at 0x7FFABF46146B Some Mod.dll+000146B\t");
    assert_eq!(
        (unnamed.name, unnamed.module.as_deref()),
        (None, Some("Some Mod.dll"))
    );
}

#[test]
fn a_cut_report_gives_what_it_has() {
    for (text, last) in [(NEW, "MODULES:"), (OLD, "PLUGINS:"), (FRAMEWORK, "Modules")] {
        let cut = &text[..text.find(last).unwrap()];
        let crash = crash(cut);
        assert!(!crash.complete, "{last}");
        assert!(crash.exception.is_some() && !crash.frames.is_empty());
    }
    // In the middle of the plugins, which the count of them shows.
    assert!(!crash(&NEW[..NEW.len() - 40]).complete);
    // Crash Logger had to give up. It then writes a short call stack at least.
    let head = &NEW[..NEW.find("POSSIBLE RELEVANT").unwrap()];
    let gave_up = "===== CRASH LOGGER TIMEOUT =====\nCrash analysis did not finish within 60 s.\nStopped in section: print_relevant_objects\nThe crash log above is incomplete.\nCALL STACK (module+offset only):\n\tSkyrimSE.exe+032D88A\n\t<no module>+1112222\n\tSomeMod.dll+0012345\n";
    let crash = crash(&format!("{head}{gave_up}"));
    assert!(!crash.complete);
    let frames: Vec<_> = crash.frames.iter().map(place).collect();
    assert_eq!(
        frames,
        [
            ("SkyrimSE.exe", 0x032D88A),
            ("-", 0),
            ("SomeMod.dll", 0x0012345)
        ]
    );
    assert!(!self::crash(&format!("{NEW}\n===== CRASH LOGGER INTERNAL ERROR =====\n")).complete);
}

#[test]
fn line_ends_of_windows() {
    for text in [NEW, OLD, THROWN, TRAINWRECK, FRAMEWORK] {
        let unix = text.replace("\r\n", "\n");
        assert_eq!(crash(&unix.replace('\n', "\r\n")), crash(&unix));
    }
}

#[test]
fn other_texts_are_no_reports() {
    for text in [
        "",
        "\n\n",
        "Hello",
        "SKSE64 runtime: initialize (version = 2.2.6 01064920 0, os = 6)",
    ] {
        assert_eq!(read(text.as_bytes()), None, "{text}");
    }
    let dump = include_bytes!("../../tests/fixtures/freezedump.log");
    assert_eq!(read(dump), None);
}

#[test]
fn signatures() {
    // Windows and frames that were only found in memory are left out.
    assert_eq!(
        signature(NEW),
        Signature {
            fine: "EXCEPTION_ACCESS_VIOLATION|SkyrimSE#21488+3A|somemod.dll@1.2.0+12345|SkyrimSE#21600+1F0|SkyrimSE@1.6.1170+340000".into(),
            coarse: Some("EXCEPTION_ACCESS_VIOLATION|somemod.dll".into()),
        }
    );
    // The place of a thrown exception is always in Windows.
    let thrown = signature(THROWN);
    assert_eq!(thrown.fine, "C++ Exception|somemod.dll@1.2.0+12345");
    assert_eq!(thrown.coarse.as_deref(), Some("C++ Exception|somemod.dll"));
    let framework = signature(FRAMEWORK);
    assert_eq!(framework.fine, "?|SkyrimSE@1.5.97+D6DDDA|somemod.dll+12345");
    let trainwreck = signature(TRAINWRECK);
    assert!(trainwreck.fine.ends_with("|somemod.dll@1.2+12345"));
}

#[test]
fn a_signature_survives_a_new_start_and_a_new_game() {
    // Other addresses, another time, and another version of the game with the same function.
    let again = NEW
        .replace("0x7FF6F0", "0x7FF7AB")
        .replace("0x7FFB11", "0x7FFC99")
        .replace("2026-12-27 15:04:05", "2026-12-28 09:00:00")
        .replace("032D88A", "033F00A")
        .replace("+0340000\n", "+0341000 -> 22000+0x10\n")
        .replace("v1.6.1170", "v1.6.1179");
    let (first, second) = (signature(NEW), signature(&again));
    let start = |fine: &str| fine.rsplit_once('|').map(|(start, _)| start.to_owned());
    assert_eq!(start(&first.fine), start(&second.fine));
    assert_eq!(first.coarse, second.coarse);
    assert_ne!(
        signature(&NEW.replace("+0012345\t", "+0012346\t")).fine,
        first.fine
    );
}

#[test]
fn signatures_of_the_game_alone() {
    let report = |frames: &str| {
        let head = "Skyrim SSE v1.6.1170\nUnhandled exception \"X\" at 0x000000000000\n";
        crash(&format!("{head}PROBABLE CALL STACK:\n{frames}")).signature()
    };
    // The same function of the game means a related crash. SKSE only passes calls on.
    let game = "\t[ 0] 0x7FF1 ntdll.dll+0000001\n\t[ 1] 0x7FF2 skse64_1_6_1170.dll+0000002\n\t[ 2] 0x7FF3 SkyrimSE.exe+0000003 -> 5+0x6\n";
    let game = report(game).unwrap();
    assert_eq!(game.fine, "X|skse64_1_6_1170.dll+2|SkyrimSE#5+6");
    assert_eq!(game.coarse.as_deref(), Some("X|SkyrimSE#5"));
    // Without an Address Library, the version of the game must be the same.
    let bare = report("\t[ 0] 0x7FF2 usvfs_x64.dll+0000002\n\t[ 1] 0x7FF3 SkyrimSE.exe+0D6DDDA\n");
    assert_eq!(
        bare.unwrap().coarse.as_deref(),
        Some("X|SkyrimSE@1.6.1170+D6DDDA")
    );
    // Without a call stack, the place of the exception is all there is.
    let head = "Unhandled exception \"X\" at 0x7FF1 SomeMod.dll+0000012\n";
    let head = crash(&format!("Skyrim SSE v1.6.1170\n{head}")).signature();
    let head = head.unwrap();
    assert_eq!(head.fine, "X|somemod.dll+12");
    assert_eq!(head.coarse.as_deref(), Some("X|somemod.dll"));
    // Nothing to compare.
    assert_eq!(report("\t[ 0] 0x7FF1 ntdll.dll+0000001\n"), None);
    // Leftovers in memory are better than nothing.
    let scan = "\t[ 0][P] 0x0 <no module>\n\t[ 1][S] 0x7FF2 SomeMod.dll+0000002\n";
    let scan = report(scan).unwrap();
    assert_eq!((&*scan.fine, scan.coarse), ("X|somemod.dll+2", None));
}

#[test]
fn drivers_and_mods() {
    for module in [
        "ntdll.dll",
        "KERNELBASE.dll",
        "VCRUNTIME140_1.dll",
        "nvwgf2umx.dll",
        "igd12um64xel.dll",
        "SkyrimSE.exe",
        "skse64_1_6_1170.dll",
        "usvfs_x64.dll",
        "NetScriptFramework.Runtime.dll",
    ] {
        assert!(!of_a_mod(module), "{module}");
    }
    for module in [
        "SomeMod.dll",
        "Ignite.dll",
        "EngineFixes.dll",
        "d3dx9_42.dll",
        "hdtsmp64.dll",
    ] {
        assert!(of_a_mod(module), "{module}");
    }
}

#[test]
fn serialises_for_the_interface() {
    let json = serde_json::to_value(crash(THROWN)).unwrap();
    assert_eq!(json["logger"], "crashLogger");
    assert_eq!(json["loggerVersion"], "1.29.5.0");
    assert_eq!(
        json["thrown"]["type"],
        "nlohmann::json_abi_v3_11_2::detail::parse_error"
    );
    assert_eq!(json["missingMasters"][0]["neededBy"][1], "Middle.esp");
}

#[test]
fn the_session_before() {
    let end = |line: &str| {
        let log = format!("[2026-12-27 15:04:05.678] [info] CrashLoggerSSE v1.29.5\n[2026-12-27 15:04:05.679] [warning] {line}\n[2026-12-27 15:04:05.680] [info] Ready\n");
        previous_session(log.as_bytes()).map(|previous| (previous.end, previous.exception))
    };
    let complete = end("Previous session ended with a complete crash log");
    assert_eq!(complete, Some((SessionEnd::Reported, None)));
    let started = "Previous session: crash handler started (exception 0xC0000005) but";
    let cut = end(&format!(
        "{started} did not finish the log. The crash log may be missing or incomplete"
    ));
    assert_eq!(cut, Some((SessionEnd::CutReport, Some(0xC000_0005))));
    let none = end(&format!(
        "{started} never created the log file. The crash log may be missing or incomplete"
    ));
    assert_eq!(none, Some((SessionEnd::NoReport, Some(0xC000_0005))));
    let stopped = end("Previous session stopped shortly after a fatal-class exception (0xC0000409 at 0x7FF6F03FD88A on thread 1234) without the crash handler running. The exception was likely handled by other code");
    assert_eq!(stopped, Some((SessionEnd::Unhandled, Some(0xC000_0409))));
    assert_eq!(end("All is well"), None);
    assert_eq!(previous_session(b""), None);
}
