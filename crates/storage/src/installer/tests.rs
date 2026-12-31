use super::{
    choose::{evaluate, Facts, Kind, Plan, State},
    config::{self, info, Config, Rule},
    layout::{self, guess},
    xml::parse,
    Choice, Files,
};
use crate::{
    launcher::fixture,
    plugins::tests::{off, on, plugin, World},
    unpack::Member,
};

/// A slash at the end makes a folder.
fn files(paths: &[&str]) -> Files {
    let folders = paths.iter().filter_map(|path| path.strip_suffix('/'));
    let folders = folders.map(str::to_lowercase).collect();
    let paths = paths.iter().filter(|path| !path.ends_with('/'));
    let list = paths.map(|path| Member {
        key: path.to_lowercase(),
        path: (*path).to_owned(),
        bytes: 1,
    });
    Files::new(list.collect(), folders)
}
/// The final paths, each with where it comes from.
fn result(plan: &Plan, files: &Files) -> Vec<(String, String)> {
    let all = plan.files.values();
    all.map(|(path, at)| (path.clone(), files.list[*at].path.clone()))
        .collect()
}
fn installed(paths: &[&str]) -> (Vec<String>, Vec<(String, usize)>) {
    let files = files(paths);
    let (kind, config, left_out, _) = guess(&files);
    assert_eq!(kind, "plain", "{paths:?}");
    let plan = evaluate(&config, &files, &Facts::default(), &[]).unwrap();
    let left = left_out.into_iter().map(|left| (left.path, left.files));
    let paths = result(&plan, &files).into_iter().map(|(path, _)| path);
    (paths.collect(), left.collect())
}

/// An installer in a folder of its own, with the files that it can use.
struct Lab {
    files: Files,
    config: Config,
    facts: Facts,
}
impl Lab {
    fn new(paths: &[&str], xml: &str) -> Self {
        let paths: Vec<_> = paths.iter().map(|path| format!("Wrap/{path}")).collect();
        let mut files = files(&paths.iter().map(String::as_str).collect::<Vec<_>>());
        files.base = "wrap/".into();
        let config = config::read(xml.as_bytes(), &files).expect("a readable installer");
        Self {
            files,
            config,
            facts: Facts::default(),
        }
    }
    fn plan(&self, choices: &[(usize, usize, &[usize])]) -> Plan {
        let choices: Vec<_> = choices
            .iter()
            .map(|&(step, group, options)| Choice {
                step,
                group,
                options: options.to_vec(),
                names: Vec::new(),
            })
            .collect();
        evaluate(&self.config, &self.files, &self.facts, &choices).unwrap()
    }
    /// The final paths and what is chosen, as "step.group.option".
    fn run(&self, choices: &[(usize, usize, &[usize])]) -> (Vec<String>, Vec<String>) {
        let plan = self.plan(choices);
        let mut on = Vec::new();
        for (s, step) in plan.steps.iter().enumerate() {
            for (g, group) in step.groups.iter().enumerate() {
                for (o, option) in group.options.iter().enumerate() {
                    if option.selected {
                        on.push(format!("{s}.{g}.{o}"));
                    }
                }
            }
        }
        (plan.files.values().map(|f| f.0.clone()).collect(), on)
    }
    /// The visible pages with what is chosen on them.
    fn shown(&self) -> Vec<String> {
        let plan = self.plan(&[]);
        let steps = plan.steps.iter().filter(|step| step.visible);
        let shown = steps.map(|step| {
            let options = step.groups.iter().flat_map(|group| &group.options);
            let on = options.filter(|option| option.selected);
            let on: Vec<_> = on.map(|option| option.name.as_str()).collect();
            format!("{}: {}", step.name, on.join(", "))
        });
        shown.collect()
    }
    /// The final paths with where they come from.
    fn copied(&self, choices: &[(usize, usize, &[usize])]) -> Vec<String> {
        let copied = result(&self.plan(choices), &self.files).into_iter();
        copied
            .map(|(path, from)| format!("{path} < {}", &from["Wrap/".len()..]))
            .collect()
    }
    fn source(&self, choices: &[(usize, usize, &[usize])], path: &str) -> String {
        let plan = self.plan(choices);
        let (_, at) = plan.files[path];
        self.files.list[at].path["Wrap/".len()..].to_owned()
    }
}

fn option(name: &str, kind: &str, inner: &str) -> String {
    let kind = match kind.starts_with('<') {
        true => kind.to_owned(),
        false => format!("<type name=\"{kind}\"/>"),
    };
    format!("<plugin name=\"{name}\"><description>{name}</description>{inner}<typeDescriptor>{kind}</typeDescriptor></plugin>")
}
fn file(source: &str) -> String {
    format!("<files><file source=\"{source}\"/></files>")
}
fn flag(name: &str, value: &str) -> String {
    format!("<conditionFlags><flag name=\"{name}\">{value}</flag></conditionFlags>")
}
fn group(rule: &str, options: &[String]) -> String {
    format!(
        "<group name=\"{rule}\" type=\"{rule}\"><plugins order=\"Explicit\">{}</plugins></group>",
        options.concat()
    )
}
fn step(visible: &str, groups: &[String]) -> String {
    format!("<installStep name=\"Step\"><visible>{visible}</visible><optionalFileGroups order=\"Explicit\">{}</optionalFileGroups></installStep>", groups.concat())
}
fn steps(steps: &[String]) -> String {
    format!(
        "<config><installSteps order=\"Explicit\">{}</installSteps></config>",
        steps.concat()
    )
}

#[test]
fn a_plain_mod_goes_into_data_whatever_is_wrapped_around_it() {
    let good = ["Meshes/tree.nif", "Oak.esp"];
    for wrap in ["", "Oak 1.2/", "Data/", "Oak 1.2/dATA/", "a/b/c/Data/"] {
        let paths = good.map(|path| format!("{wrap}{path}"));
        let (found, left) = installed(&[&paths[0], &paths[1]]);
        assert_eq!(found, good, "{wrap}");
        assert!(left.is_empty(), "{wrap}");
    }
    // Whatever else is beside the known folders belongs to the mod.
    assert_eq!(
        installed(&["Oak/textures/a.dds", "Oak/Custom/a.json", "Oak/Oak.txt"]).0,
        ["Custom/a.json", "Oak.txt", "textures/a.dds"]
    );
    // A folder with a known name deeper inside does not count.
    assert_eq!(
        installed(&["textures/oak/scripts/a.dds"]).0,
        ["textures/oak/scripts/a.dds"]
    );
    // Nothing but settings still is a mod.
    assert_eq!(installed(&["Oak 1.2/Oak_KID.ini"]).0, ["Oak_KID.ini"]);
    for folder in layout::FOLDERS {
        let file = format!("{folder}/oak.any");
        assert_eq!(installed(&[&format!("Oak 1.2/{file}")]).0, [file]);
    }
    // Newer versions of some plugins have a folder for theirs.
    let own = [
        "BaseObjectSwapper/Oak_SWAP.ini",
        "KeywordItemDistributor/Oak_KID.ini",
    ];
    for wrap in ["", "Oak 1.2/"] {
        let [swap, kid] = own.map(|path| format!("{wrap}{path}"));
        assert_eq!(installed(&[&swap, &kid]).0, own, "{wrap}");
        assert_eq!(installed(&[&kid]).0, own[1..], "{wrap}");
    }
}

#[test]
fn files_that_do_not_belong_into_data_are_reported() {
    let (found, left) = installed(&[
        "skse64_2_02_06/Data/Scripts/Actor.pex",
        "skse64_2_02_06/Data/desktop.ini",
        "skse64_2_02_06/skse64_loader.exe",
        "skse64_2_02_06/skse64_1_6_1170.dll",
        "skse64_2_02_06/src/common/a.cpp",
        "skse64_2_02_06/src/scripts/b.cpp",
        "Readme/readme.txt",
    ]);
    assert_eq!(
        found,
        [
            "Root/skse64_1_6_1170.dll",
            "Root/skse64_loader.exe",
            "Scripts/Actor.pex"
        ]
    );
    let wrap = |path: &str| format!("skse64_2_02_06/{path}");
    assert_eq!(
        left,
        [
            ("Readme".into(), 1),
            (wrap("Data/desktop.ini"), 1),
            (wrap("src"), 2),
        ]
    );
    // The one is no program to replace, and nobody can say where the other one belongs.
    let odd = files(&["Oak.esp", "SkyrimSE.exe", "oak.dll", "ENB Light.esp"]);
    let (_, _, left_out, _) = guess(&odd);
    let reasons: Vec<_> = left_out.iter().map(|l| (&*l.path, l.reason)).collect();
    assert_eq!(reasons.len(), 2);
    assert!(reasons[0] == ("oak.dll", layout::BESIDE));
    assert!(reasons[1].0 == "SkyrimSE.exe" && reasons[1].1.contains("never replaces"));
}

#[test]
fn files_for_the_game_folder_get_into_root() {
    // The archive of ENB itself, a preset, and what loads other DLLs early.
    let enb = [
        "InjectorVersion/ENBInjector.exe",
        "InjectorVersion/enbhost.exe",
        "WrapperVersion/d3d11.dll",
        "WrapperVersion/enblocal.ini",
        "license_en.txt",
    ];
    let (found, left) = installed(&enb);
    assert_eq!(found, ["Root/d3d11.dll", "Root/enblocal.ini"]);
    assert_eq!(left[0], ("InjectorVersion".into(), 2));
    let preset = [
        "Rudy/enbseries.ini",
        "Rudy/enbseries/enbeffect.fx",
        "Rudy/Data/ENB Light.esp",
        "Rudy/readme.txt",
    ];
    let (found, left) = installed(&preset);
    assert_eq!(
        found,
        [
            "ENB Light.esp",
            "Root/enbseries.ini",
            "Root/enbseries/enbeffect.fx"
        ]
    );
    assert_eq!(left, [("Rudy/readme.txt".into(), 1)]);
    let early = ["d3dx9_42.dll", "other.dll", "own.ini", "notes.txt"];
    let (found, left) = installed(&early);
    assert_eq!(
        found,
        ["Root/d3dx9_42.dll", "Root/other.dll", "Root/own.ini"]
    );
    assert_eq!(left, [("notes.txt".into(), 1)]);
    // A mod for Root Builder.
    let root = [
        "Oak/Root/tool.exe",
        "Oak/Root/Data/textures/a.dds",
        "Oak/meshes/a.nif",
    ];
    let (found, _) = installed(&root);
    assert_eq!(found, ["meshes/a.nif", "Root/tool.exe", "textures/a.dds"]);
    // The preset comes along with what is in the folder inside, but not with one next to it.
    let (found, _) = installed(&["enbseries.ini", "Main/textures/a.dds"]);
    assert_eq!(found, ["Root/enbseries.ini", "textures/a.dds"]);
    let beside = files(&["ENB/enbseries.ini", "Main/textures/a.dds"]);
    let (kind, config, _, _) = guess(&beside);
    let options = &config.steps[0].groups[0].options;
    assert_eq!(kind, "packages");
    assert_eq!([&*options[0].name, &*options[1].name], ["ENB", "Main"]);
    assert!(options[0].kind == Kind::Optional && options[1].kind == Kind::Recommended);
    // Programs bring DLLs that Skyrim must not find.
    let tool = files(&["Tool/bin/Qt5Core.dll", "Tool/bin/tool.exe"]);
    assert!(guess(&tool).3);
    assert_eq!(
        installed(&["Tool/bin/Qt5Core.dll", "Tool/bin/tool.exe"]).0,
        ["Tool/bin/Qt5Core.dll", "Tool/bin/tool.exe"]
    );
}

#[test]
fn a_data_folder_wins_over_the_files_beside_it() {
    let paths = [
        "Data/Oak.esp",
        "Data/Data/b.dds",
        "oak.esp",
        "Low.esp",
        "readme.txt",
        "textures/a.dds",
    ];
    let files = files(&paths);
    let (_, config, left, _) = guess(&files);
    let plan = evaluate(&config, &files, &Facts::default(), &[]).unwrap();
    let found = result(&plan, &files);
    let found: Vec<_> = found.iter().map(|(a, b)| (&**a, &**b)).collect();
    assert_eq!(
        found,
        [
            ("b.dds", "Data/Data/b.dds"),
            ("Low.esp", "Low.esp"),
            ("Oak.esp", "Data/Oak.esp"),
            ("textures/a.dds", "textures/a.dds"),
        ]
    );
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].path, "readme.txt");
}

#[test]
fn unknown_contents_stay_as_they_are_packed() {
    let paths = ["Oak/notes/a.txt", "Oak/b.bin", "Data"];
    let files = files(&paths);
    let (kind, _, left, unknown) = guess(&files);
    assert!(kind == "plain" && left.is_empty() && unknown);
    assert_eq!(
        installed(&paths).0,
        ["Data", "Oak/b.bin", "Oak/notes/a.txt"]
    );
    assert!(layout::AS_PACKED.contains("just as they are packed"));
}

#[test]
fn an_archive_in_an_archive_says_so() {
    let world = World::new();
    let notes = |files: &[(&str, &[u8])]| {
        let zip = world.zip("Oak", files);
        super::Package::open(&zip, |_| true).unwrap().notes
    };
    let inner = ("Oak/Oak 1.0.7Z", &b"7z"[..]);
    assert_eq!(
        notes(&[inner, ("Read me.txt", b"")]),
        [layout::PACKED_TWICE]
    );
    assert_eq!(notes(&[("Read me.txt", b"")]), [layout::AS_PACKED]);
    // It is a mod already, such as one with its sources beside it.
    assert_eq!(notes(&[inner, ("Oak.esp", b"TES4")]), [""; 0]);
}

#[test]
fn several_folders_like_data_become_packages() {
    let paths = [
        "Oak/10 Autumn/textures/leaf.dds",
        "Oak/00 Core/Data/textures/Leaf.dds",
        "Oak/00 Core/Data/Oak.esp",
        "Oak/20 patch/Patch.esp",
        "Oak/--Later/textures/x.dds",
        "Oak/Docs/meshes/x.nif",
        "Oak/readme.txt",
    ];
    let files = files(&paths);
    let (kind, config, left, _) = guess(&files);
    assert_eq!(kind, "packages");
    let group = &config.steps[0].groups[0];
    assert!(group.rule == Rule::Any);
    let names: Vec<_> = group.options.iter().map(|o| o.name.as_str()).collect();
    assert_eq!(names, ["00 Core", "10 Autumn", "20 patch"]);
    let left: Vec<_> = left.iter().map(|left| left.path.as_str()).collect();
    assert_eq!(left, ["Oak/--Later", "Oak/Docs", "Oak/readme.txt"]);

    let run = |options: Option<&[usize]>| {
        let choices = options.map(|options| Choice {
            step: 0,
            group: 0,
            options: options.to_vec(),
            names: Vec::new(),
        });
        let choices: Vec<_> = choices.into_iter().collect();
        evaluate(&config, &files, &Facts::default(), &choices).unwrap()
    };
    let core = result(&run(None), &files);
    assert_eq!(core[0], ("Oak.esp".into(), paths[2].into()));
    assert_eq!(core[1], ("textures/Leaf.dds".into(), paths[1].into()));
    let both = result(&run(Some(&[1, 0])), &files);
    assert_eq!(both[1], ("textures/leaf.dds".into(), paths[0].into()));
    assert!(run(Some(&[])).problems[0].blocking);

    // Without numbers, the first one is what the author put first.
    let plain = self::files(&["B/x/textures/b.dds", "A/x/textures/a.dds"]);
    let (_, config, _, _) = guess(&plain);
    let options = &config.steps[0].groups[0].options;
    assert_eq!([&*options[0].name, &*options[1].name], ["A/x", "B/x"]);
    assert!(options[0].kind == Kind::Recommended && options[1].kind == Kind::Optional);
}

#[test]
fn each_kind_of_group_suggests_and_checks_its_options() {
    let all = [
        "Optional",
        "Recommended",
        "Recommended",
        "NotUsable",
        "CouldBeUsable",
    ];
    let lab = |rule: &str, kinds: &[&str]| {
        let options: Vec<_> = kinds
            .iter()
            .map(|kind| option("O", kind, &file("a")))
            .collect();
        Lab::new(&["a"], &steps(&[step("", &[group(rule, &options)])]))
    };
    let run = |rule: &str, kinds: &[&str], options: Option<&[usize]>| {
        let lab = lab(rule, kinds);
        let choice = options.map(|options| (0, 0, options));
        let choices: Vec<_> = choice.into_iter().collect();
        let (_, on) = lab.run(&choices);
        let on: String = on.iter().map(|on| &on[4..]).collect();
        let plan = lab.plan(&choices);
        let blocked = plan.problems.iter().any(|problem| {
            let starts = ["Choose an option", "Choose only"];
            problem.blocking
                && starts
                    .iter()
                    .any(|start| problem.message.starts_with(start))
        });
        (on, blocked)
    };
    let fine = |on: &str| (on.to_owned(), false);
    assert_eq!(run("SelectAny", &all, None), fine("12"));
    assert_eq!(run("SelectAll", &all, None), fine("01234"));
    assert_eq!(run("SelectAll", &all, Some(&[])), fine("01234"));
    assert_eq!(run("SelectExactlyOne", &all, None), fine("1"));
    assert_eq!(run("SelectAtMostOne", &all, None), fine("1"));
    assert_eq!(run("SelectAtLeastOne", &all, None), fine("12"));
    // Nothing is recommended.
    let few = ["NotUsable", "CouldBeUsable", "Optional"];
    assert_eq!(run("SelectExactlyOne", &few, None), fine("2"));
    assert_eq!(run("SelectAtLeastOne", &few, None), fine("2"));
    assert_eq!(run("SelectAtMostOne", &few, None), fine(""));
    assert_eq!(run("SelectAny", &few, None), fine(""));
    assert_eq!(run("SelectExactlyOne", &few[..2], None), fine("1"));
    assert_eq!(run("SelectExactlyOne", &few[..1], None), fine(""));
    // What the user can and cannot do.
    let must = ["Required", "Optional", "Required", "NotUsable"];
    assert_eq!(run("SelectAny", &must, Some(&[1, 3])), fine("012"));
    assert_eq!(run("SelectExactlyOne", &must, Some(&[1])), fine("02"));
    assert_eq!(
        run("SelectExactlyOne", &few, Some(&[])),
        (String::new(), true)
    );
    assert_eq!(
        run("SelectAtLeastOne", &few, Some(&[])),
        (String::new(), true)
    );
    assert_eq!(
        run("SelectAtMostOne", &all, Some(&[0, 1])),
        ("01".into(), true)
    );
    assert_eq!(
        run("SelectExactlyOne", &all, Some(&[0, 1])),
        ("01".into(), true)
    );
    assert_eq!(run("SelectAtMostOne", &all, Some(&[])), fine(""));

    let lab = lab("SelectAny", &all);
    for (step, group, options) in [(1, 0, vec![]), (0, 1, vec![]), (0, 0, vec![5])] {
        let names = Vec::new();
        let choice = Choice {
            step,
            group,
            options,
            names,
        };
        let result = evaluate(&lab.config, &lab.files, &lab.facts, &[choice]);
        assert_eq!(result.err().unwrap().code, "INVALID_CHOICES");
    }
}

#[test]
fn flags_decide_about_steps_options_and_conditional_files() {
    let asks = |value: &str| format!("<flagDependency flag=\"size\" value=\"{value}\"/>");
    let xml = steps(&[
        step(
            "",
            &[
                group(
                    "SelectExactlyOne",
                    &[
                        option("2K", "Optional", &flag("size", " 2k ")),
                        option("4K", "Recommended", &flag("size", "4k")),
                    ],
                ),
                // The same step already knows what was chosen above.
                group(
                    "SelectAny",
                    &[option(
                        "Parallax",
                        &format!("<dependencyType><defaultType name=\"NotUsable\"/><patterns><pattern><dependencies>{}</dependencies><type name=\"Recommended\"/></pattern><pattern><dependencies/><type name=\"Optional\"/></pattern></patterns></dependencyType>", asks("4k")),
                        &file("parallax"),
                    )],
                ),
            ],
        ),
        step(
            &asks("2k"),
            &[group(
                "SelectAll",
                &[option("Small", "Optional", &(file("small") + &flag("hidden", "on")))],
            )],
        ),
        step(
            "<flagDependency flag=\"hidden\" value=\"\"/>",
            &[group("SelectAll", &[option("Big", "Optional", &file("big"))])],
        ),
    ])
    .replace(
        "</config>",
        &format!("<conditionalFileInstalls><patterns><pattern><dependencies>{}</dependencies>{}</pattern><pattern><dependencies operator=\"Or\">{}{}</dependencies>{}</pattern><pattern><dependencies operator=\"Or\"/>{}</pattern></patterns></conditionalFileInstalls></config>",
            asks("2k"), file("c2"), asks("4k"), asks("8k"), file("c4"), file("never")),
    );
    let lab = Lab::new(&["parallax", "small", "big", "c2", "c4", "never"], &xml);
    let (found, on) = lab.run(&[]);
    assert_eq!(found, ["big", "c4", "parallax"]);
    assert_eq!(on, ["0.0.1", "0.1.0", "2.0.0"]);
    let plan = lab.plan(&[(0, 0, &[0])]);
    let visible: Vec<_> = plan.steps.iter().map(|step| step.visible).collect();
    assert_eq!(visible, [true, true, false]);
    assert!(plan.steps[0].groups[1].options[0].kind == Kind::Optional);
    // The last step is hidden now, so what was chosen there does not count.
    let (found, _) = lab.run(&[(0, 0, &[0]), (2, 0, &[0])]);
    assert_eq!(found, ["c2", "small"]);
    let kept: Vec<_> = plan.choices.iter().map(|c| (c.step, c.group)).collect();
    assert_eq!(kept, [(0, 0), (0, 1), (1, 0)]);
    assert_eq!(plan.choices[0].names, ["2K"]);
}

#[test]
fn conditions_ask_for_files_and_versions() {
    let when = |inner: &str| {
        let xml = format!("<config><conditionalFileInstalls><patterns><pattern><dependencies>{inner}</dependencies>{}</pattern></patterns></conditionalFileInstalls></config>", file("a"));
        let mut lab = Lab::new(&["a"], &xml);
        for (key, state) in [
            ("oak.esp", State::Active),
            ("pine.esp", State::Inactive),
            ("skse/plugins/oak.dll", State::Active),
        ] {
            lab.facts.files.insert(key.into(), state);
        }
        lab.facts.game = Some([1, 6, 1170, 0]);
        lab.facts.script_extender = Some(true);
        !lab.run(&[]).0.is_empty()
    };
    let file =
        |name: &str, state: &str| format!("<fileDependency file=\"{name}\" state=\"{state}\"/>");
    assert!(when(&file("OAK.esp", "Active")));
    assert!(when(&file("Data\\Oak.esp", "Active")));
    assert!(when(&file("SKSE\\Plugins/Oak.dll", "Active")));
    assert!(!when(&file("Oak.esp", "Inactive")));
    assert!(when(&file("Pine.esp", "Inactive")));
    assert!(!when(&file("Pine.esp", "Active")));
    assert!(!when(&file("Pine.esp", "Missing")));
    assert!(when(&file("Birch.esp", "Missing")));
    assert!(when(&file("../../Birch.esp", "Missing")));
    assert!(!when(&file("../../Birch.esp", "Active")));
    for (tag, version, met) in [
        ("gameDependency", "1.6.1170", true),
        ("gameDependency", "1.5.97.0", true),
        ("gameDependency", "1.6.1170.1", false),
        ("gameDependency", "1.10", false),
        ("fommDependency", "99", true),
        ("skseDependency", "2.0", true),
        ("nvseDependency", "1", true),
    ] {
        let asks = format!("<{tag} version=\"{version}\"/>");
        assert_eq!(when(&asks), met, "{asks}");
    }
    let (yes, no) = (file("Oak.esp", "Active"), file("Oak.esp", "Missing"));
    assert!(!when(&format!("{yes}{no}")));
    assert!(when(&format!(
        "<dependencies operator=\"Or\">{no}<dependencies>{yes}{yes}</dependencies></dependencies>{yes}"
    )));
}

#[test]
fn destinations_and_priorities_decide_what_wins() {
    let paths = [
        "Main/Textures/a.dds",
        "Main/Textures/sub/b.dds",
        "Low/a.dds",
        "High/a.dds",
        "Readme.txt",
        "One.esp",
    ];
    let required = |inner: &str| {
        format!("<config><requiredInstallFiles>{inner}</requiredInstallFiles></config>")
    };
    let run = |inner: &str| Lab::new(&paths, &required(inner)).run(&[]).0;
    // Without a destination, a file stays where the archive has it.
    assert_eq!(
        run("<file source=\"Main\\Textures\\a.dds\"/>"),
        ["Main/Textures/a.dds"]
    );
    for dest in ["", ".", "\\", "Data", "Data\\", "data/"] {
        assert_eq!(
            run(&format!(
                "<file source=\"one.ESP\" destination=\"{dest}\"/>"
            )),
            ["One.esp"],
            "{dest}"
        );
        assert_eq!(
            run(&format!("<folder source=\"Main\" destination=\"{dest}\"/>")),
            ["Textures/a.dds", "Textures/sub/b.dds"],
            "{dest}"
        );
    }
    for (dest, path) in [
        ("Docs\\", "Docs/Readme.txt"),
        ("Docs/Oak.txt", "Docs/Oak.txt"),
        ("/Data/Docs//./Oak.txt", "Docs/Oak.txt"),
    ] {
        let found = run(&format!(
            "<file source=\"Readme.txt\" destination=\"{dest}\"/>"
        ));
        assert_eq!(found, [path]);
    }
    assert_eq!(
        run("<folder source=\"Main/Textures\"/>")[0],
        "Main/Textures/a.dds"
    );
    assert_eq!(run("<file source=\"Main\" destination=\"\"/>").len(), 2);
    assert_eq!(
        run("<folder source=\"Readme.txt\" destination=\"Docs/\"/>"),
        ["Docs/Readme.txt"]
    );

    let item = |from: &str, priority: &str| {
        format!("<folder source=\"{from}\" destination=\"textures\" {priority}/>")
    };
    let wins = |inner: String| Lab::new(&paths, &required(&inner)).source(&[], "textures/a.dds");
    // The later one wins, unless an earlier one has a higher priority.
    assert_eq!(wins(item("High", "") + &item("Low", "")), "Low/a.dds");
    assert_eq!(
        wins(item("High", "priority=\"1\"") + &item("Low", "")),
        "High/a.dds"
    );
    assert_eq!(
        wins(item("High", "") + &item("Low", "priority=\"-2\"")),
        "High/a.dds"
    );
    assert_eq!(
        wins(item("High", "priority=\"x\"") + &item("Low", "")),
        "Low/a.dds"
    );

    // Files of options come after required ones, and conditional files last.
    let one = |from: &str, priority: &str| format!("<files>{}</files>", item(from, priority));
    let xml = |low: &str, high: &str| {
        let steps = steps(&[step(
            "",
            &[group(
                "SelectAll",
                &[option("O", "Optional", &one("Low", low))],
            )],
        )]);
        steps
            .replace("<config>", &format!("<config><requiredInstallFiles>{}</requiredInstallFiles>", item("Main/Textures", "")))
            .replace("</config>", &format!("<conditionalFileInstalls><patterns><pattern><dependencies/>{}</pattern></patterns></conditionalFileInstalls></config>", one("High", high)))
    };
    let wins = |low, high| Lab::new(&paths, &xml(low, high)).source(&[], "textures/a.dds");
    assert_eq!(wins("", ""), "High/a.dds");
    assert_eq!(wins("priority=\"5\"", ""), "Low/a.dds");
    assert_eq!(
        wins("priority=\"-1\"", "priority=\"-1\""),
        "Main/Textures/a.dds"
    );
}

#[test]
fn some_files_come_without_their_option() {
    let inner = |name: &str| {
        format!("<files><file source=\"always\" destination=\"{name}-always\" alwaysInstall=\"true\"/><file source=\"usable\" destination=\"{name}-usable\" installIfUsable=\"true\"/><file source=\"chosen\" destination=\"{name}-chosen\"/></files>")
    };
    let options = [
        option("a", "Optional", &inner("a")),
        option("b", "NotUsable", &inner("b")),
    ];
    let shown = step("", &[group("SelectAny", &options)]);
    let hidden = step(
        "<flagDependency flag=\"x\" value=\"1\"/>",
        &[group("SelectAny", &[option("c", "Required", &inner("c"))])],
    );
    let lab = Lab::new(&["always", "usable", "chosen"], &steps(&[shown, hidden]));
    let free = ["a-always", "a-usable", "b-always", "c-always", "c-usable"];
    assert_eq!(lab.run(&[]).0, free);
    let (found, _) = lab.run(&[(0, 0, &[0])]);
    assert_eq!(found.len(), 6);
    assert!(found.contains(&"a-chosen".to_owned()));
}

#[test]
fn lists_are_sorted_by_name_unless_they_say_otherwise() {
    let steps = |order: &str| {
        let page = |name: &str, options: [&str; 3]| {
            let options = options.map(|name| option(name, "Required", ""));
            step("", &[group("SelectAny", &options)])
                .replace("name=\"Step\"", &format!("name=\"{name}\""))
        };
        let pages = [
            page("b", ["2", "10", "1"]),
            page("C", ["é", "B", "a"]),
            step("", &[]).replace("\"Step\"", "\"a\""),
        ];
        Lab::new(&["a"], &steps(&pages).replace(" order=\"Explicit\"", order)).shown()
    };
    let ascending = ["C: B, a, é", "a: ", "b: 1, 10, 2"];
    let explicit = ["b: 2, 10, 1", "C: é, B, a", "a: "];
    let descending = ["b: 2, 10, 1", "a: ", "C: é, a, B"];
    for (order, expected) in [
        (" order=\"Ascending\"", ascending),
        ("", ascending),
        (" order=\"Descending\"", descending),
        (" order=\"Explicit\"", explicit),
        (" order=\"\"", explicit),
    ] {
        assert_eq!(steps(order), expected, "{order}");
    }

    // Of two files for one place, the later one in the document still counts.
    let file = |from: &str| format!("<files><file source=\"{from}\" destination=\"X\"/></files>");
    let options = [
        option("Z", "Recommended", &file("a")),
        option("A", "Recommended", &file("b")),
    ];
    let page = step("", &[group("SelectAny", &options)]);
    let lab = Lab::new(
        &["a", "b"],
        &self::steps(&[page]).replace("Explicit", "Ascending"),
    );
    assert_eq!(lab.shown(), ["Step: A, Z"]);
    assert_eq!(lab.copied(&[]), ["X < b"]);
}

/// The letters stand for the kinds of the options: Required, recommended, optional, could be
/// usable and not usable. In the result, an option is on (x) or off (-). A capital X and = stand
/// for the same in an option that is locked. A group with an ! is not complete.
fn states(rule: &str, kinds: &str, choice: Option<&[usize]>) -> String {
    let kind = |letter| match letter {
        'R' => "Required",
        'r' => "recommended",
        'o' => "Optional",
        'c' => "CouldBeUsable",
        'n' => "NotUsable",
        other => panic!("{other}"),
    };
    let options: Vec<_> = kinds.chars().map(|k| option("", kind(k), "")).collect();
    let lab = Lab::new(&["a"], &steps(&[step("", &[group(rule, &options)])]));
    let choices: Vec<_> = choice.into_iter().map(|options| (0, 0, options)).collect();
    let group = lab.plan(&choices).steps.remove(0).groups.remove(0);
    let state = group.options.iter().map(|o| match (o.selected, o.locked) {
        (true, true) => 'X',
        (false, true) => '=',
        (true, false) => 'x',
        (false, false) => '-',
    });
    let mut text: String = state.collect();
    if !group.complete {
        text.push('!');
    }
    text
}

#[test]
fn groups_start_with_what_the_mod_recommends() {
    for (rule, kinds, expected) in [
        ("SelectExactlyOne", "ooo", "x--"),
        ("SelectExactlyOne", "orr", "-x-"),
        ("SelectExactlyOne", "nco", "=-x"),
        ("SelectExactlyOne", "nc", "=x"),
        ("SelectExactlyOne", "nn", "=="),
        ("SelectExactlyOne", "", ""),
        ("SelectExactlyOne", "roR", "==X"),
        ("SelectAtMostOne", "oco", "---"),
        ("SelectAtMostOne", "orr", "-x-"),
        ("SelectAtMostOne", "rR", "=X"),
        ("SelectAtLeastOne", "oo", "x-"),
        ("SelectAtLeastOne", "oR", "-X"),
        ("SelectAtLeastOne", "cor", "--x"),
        ("SelectAtLeastOne", "rRrn", "xXx="),
        ("SelectAtLeastOne", "n", "="),
        ("SelectAny", "oRrcn", "-Xx-="),
        ("SelectAll", "orn", "XXX"),
        // Whatever the format does not know is a group without rules.
        ("selectexactlyone", "oo", "x-"),
        ("SelectSome", "or", "-x"),
    ] {
        assert_eq!(states(rule, kinds, None), expected, "{rule} {kinds}");
    }
}

#[test]
fn choices_count_as_far_as_the_mod_allows() {
    for (rule, kinds, choice, expected) in [
        ("SelectExactlyOne", "ro", &[1][..], "-x"),
        ("SelectExactlyOne", "ro", &[], "--!"),
        ("SelectExactlyOne", "ro", &[0, 1], "xx!"),
        ("SelectExactlyOne", "oRo", &[0], "=X="),
        // Something ruled this one out after it was chosen.
        ("SelectExactlyOne", "orn", &[2], "-x="),
        ("SelectAtMostOne", "ro", &[], "--"),
        ("SelectAtMostOne", "ro", &[1], "-x"),
        ("SelectAtMostOne", "oo", &[0, 1], "xx!"),
        ("SelectAtLeastOne", "roo", &[], "---!"),
        ("SelectAtLeastOne", "roo", &[1, 2], "-xx"),
        ("SelectAtLeastOne", "Ro", &[], "X-"),
        ("SelectAny", "rRo", &[], "-X-"),
        ("SelectAny", "rRo", &[2, 2], "-Xx"),
        // The others that were chosen still count.
        ("SelectAny", "ron", &[1, 2], "-x="),
        ("SelectAll", "oo", &[], "XX"),
    ] {
        let states = states(rule, kinds, Some(choice));
        assert_eq!(states, expected, "{rule} {kinds} {choice:?}");
    }

    // Whatever the options are, a group starts out complete, and no choice moves a locked one.
    let letters = ["R", "r", "o", "c", "n"];
    let mut lists = vec![String::new()];
    for _ in 0..3 {
        let longer = lists
            .iter()
            .flat_map(|list| letters.map(|letter| format!("{list}{letter}")));
        lists.extend(longer.collect::<Vec<_>>());
    }
    lists.sort_unstable();
    lists.dedup();
    for rule in ["ExactlyOne", "AtMostOne", "AtLeastOne", "Any", "All"] {
        let rule = format!("Select{rule}");
        for list in &lists {
            let start = states(&rule, list, None);
            assert!(!start.ends_with('!'), "{rule} {list}");
            for chosen in 0..1_usize << list.len() {
                let chosen: Vec<_> = (0..list.len()).filter(|at| chosen >> at & 1 == 1).collect();
                let after = states(&rule, list, Some(&chosen));
                for (before, after) in start.chars().zip(after.chars()) {
                    let locked = "X=".contains(before) || "X=".contains(after);
                    assert!(!locked || before == after, "{rule} {list} {chosen:?}");
                }
            }
        }
    }
}

#[test]
fn items_go_where_the_mod_wants_them() {
    let required = |items: &str| {
        let files = [
            "Core/Pines.esp",
            "Core/Meshes/Tree.nif",
            "Core/Data/Data/Textures/Bark.dds",
            "Core 2/Pines.esp",
            "Nothing/",
        ];
        let xml = format!("<config><requiredInstallFiles>{items}</requiredInstallFiles></config>");
        Lab::new(&files, &xml)
    };
    for (item, expected) in [
        (
            r#"<folder source="Core" destination=""/>"#,
            &[
                "Meshes/Tree.nif < Core/Meshes/Tree.nif",
                "Pines.esp < Core/Pines.esp",
                "Textures/Bark.dds < Core/Data/Data/Textures/Bark.dds",
            ][..],
        ),
        (
            r#"<folder source="core\meshes\" destination="Data\Trees\Old"/>"#,
            &["Trees/Old/Tree.nif < Core/Meshes/Tree.nif"],
        ),
        (
            r#"<folder source="./Core//Meshes" destination="./"/>"#,
            &["Tree.nif < Core/Meshes/Tree.nif"],
        ),
        (
            r#"<file source="Core\PINES.esp" destination="Trees.esp"/>"#,
            &["Trees.esp < Core/Pines.esp"],
        ),
        // These copy nothing, and only a source that is not there is worth a note.
        (r#"<folder source="Nothing" destination=""/>"#, &[]),
        (r#"<file source="" destination="A.esp"/>"#, &[]),
        (r#"<file destination="A.esp"/><readme source="Core"/>"#, &[]),
    ] {
        // Another item, so that this is an installer in any case.
        let lab =
            required(&(item.to_owned() + r#"<file source="Core 2/Pines.esp" destination="Z"/>"#));
        let mut copied = lab.copied(&[]);
        assert_eq!(copied.pop().unwrap(), "Z < Core 2/Pines.esp", "{item}");
        assert_eq!(copied, expected, "{item}");
        assert_eq!(lab.plan(&[]).problems, [], "{item}");
    }
    let twice = r#"<file source="Core/Gone.esp"/><folder source="gone\" destination=""/>"#;
    let problems = required(&twice.repeat(2)).plan(&[]).problems;
    let problems: Vec<_> = problems
        .iter()
        .map(|p| (p.message.as_str(), p.blocking))
        .collect();
    let lacks = |name| format!("The archive lacks “{name}”, which its installer asks for.");
    assert_eq!(problems[0], (&*lacks("Core/Gone.esp"), false));
    assert_eq!(problems[1], (&*lacks("gone\\"), false));
    assert!(problems.len() == 3 && problems[2].1);
}

#[test]
fn trouble_in_an_installer_is_reported() {
    let xml = |inner: &str| {
        format!("<config><moduleDependencies><fileDependency file=\"Oak.esp\" state=\"Active\"/></moduleDependencies><requiredInstallFiles><file source=\"a\"/>{inner}</requiredInstallFiles></config>")
    };
    let problems = |inner: &str| Lab::new(&["a", "b/c"], &xml(inner)).plan(&[]).problems;
    let fine = problems("<file source=\"gone.dds\"/><folder source=\"\" destination=\"x\"/>");
    assert_eq!(fine.len(), 2);
    assert!(fine.iter().all(|problem| !problem.blocking));
    assert!(fine[0].message.contains(": Oak.esp turned on."));
    assert!(fine[1].message.contains("“gone.dds”"));
    for bad in ["..\\x", "a/../../x", "C:\\x", "con.txt", "x/y:z"] {
        let found = problems(&format!("<file source=\"a\" destination=\"{bad}\"/>"));
        assert!(found[1].blocking, "{bad}");
    }
    let clash = problems("<file source=\"b/c\" destination=\"A/c\"/>");
    assert!(clash[1].blocking && clash[1].message.contains("“a”"));

    // A small installer cannot make a large archive fill the memory.
    let many: Vec<_> = (0..5000).map(|i| format!("many/{i}")).collect();
    let many: Vec<_> = many.iter().map(String::as_str).collect();
    let lab = Lab::new(
        &many,
        &format!(
            "<config><requiredInstallFiles>{}</requiredInstallFiles></config>",
            "<folder source=\"many\" destination=\"\"/>".repeat(201)
        ),
    );
    let result = evaluate(&lab.config, &lab.files, &lab.facts, &[]);
    assert_eq!(result.err().unwrap().code, "ZIP_LIMIT");
}

#[test]
fn what_a_mod_lacks_is_named() {
    let needs = |inner: &str, facts: Facts| {
        let xml = format!("<config><moduleDependencies>{inner}</moduleDependencies><requiredInstallFiles><file source=\"a\"/></requiredInstallFiles></config>");
        let lab = Lab {
            facts,
            ..Lab::new(&["a"], &xml)
        };
        let notes = lab.plan(&[]).problems.into_iter().map(|problem| {
            assert!(!problem.blocking);
            let (_, rest) = problem.message.split_once(": ").unwrap();
            rest.split(". Read").next().unwrap().to_owned()
        });
        notes.collect::<Vec<_>>()
    };
    let known = || Facts {
        files: [("on.esp".to_owned(), State::Active)].into(),
        game: Some([1, 6, 1170, 0]),
        script_extender: Some(false),
        advice: Vec::new(),
    };
    let all = "<gameDependency version=\"9\"/><gameDependency version=\"1.6\"/><fileDependency file=\"Off.esp\" state=\"Active\"/>
        <dependencies operator=\"Or\"><fileDependency file=\"On.esp\" state=\"Inactive\"/><fileDependency file=\"On.esp\" state=\"Missing\"/></dependencies>
        <fileDependency file=\"..\\Tool.exe\" state=\"Active\"/><flagDependency flag=\"a\" value=\"b\"/><skseDependency version=\"2\"/>";
    assert_eq!(
        needs(all, known()),
        ["Skyrim 9.0.0.0 or newer, Off.esp turned on, On.esp turned off or no On.esp, ..\\Tool.exe turned on, a set to b, SKSE"]
    );
    // Nothing keeps an option from someone whose game is not known.
    let game = "<gameDependency version=\"9\"/><skseDependency version=\"2\"/>";
    assert_eq!(needs(game, Facts::default()), [""; 0]);
    assert_eq!(needs("", known()), [""; 0]);
}

#[test]
fn conditions_ask_the_profile_and_the_game() {
    let mut world = World::new();
    world.choose_game(&[
        ("SkyrimSE.exe", &fixture()),
        ("Data/Skyrim.esm", &plugin(1, &[])),
        ("Data/Game.ini", b""),
    ]);
    let any = plugin(0, &[]);
    let files: [(&str, &[u8]); 4] = [
        ("On.esp", &any),
        ("Off.esp", &any),
        ("meshes/Deep.esp", &any),
        ("SKSE/Some.dll", b""),
    ];
    world.add("Other", &files);
    let order = vec![on("On.esp"), off("Off.esp")];
    world.plugins(Some(order)).unwrap();

    let file =
        |file: &str, state: &str| format!("<fileDependency file=\"{file}\" state=\"{state}\"/>");
    let game = |version: &str| format!("<gameDependency version=\"{version}\"/>");
    let conditions = [
        (file("on.ESP", "Active"), true),
        (file("Data\\On.esp", "Active"), true),
        (file("On.esp", "Inactive"), false),
        (file("On.esp", "Missing"), false),
        (file("Off.esp", "Active"), false),
        (file("Off.esp", "inactive"), true),
        (file("Skyrim.esm", "Active"), true),
        (file("None.esp", "Active"), false),
        (file("None.esp", "Inactive"), false),
        (file("None.esp", "Missing"), true),
        (file("meshes/On.esp", "Missing"), true),
        (file("meshes/Deep.esp", "Active"), true),
        (file("skse\\some.dll", "Active"), true),
        (file("SKSE/Some.dll", "Missing"), false),
        (file("Game.ini", "Active"), true),
        (file("../SkyrimSE.exe", "Active"), false),
        (file("../SkyrimSE.exe", "Missing"), true),
        (game("1.5.97.0"), true),
        (game("1.6.1170"), true),
        (game("1.6.1170.1"), false),
        (game("1.10"), false),
        ("<skseDependency version=\"1\"/>".to_owned(), false),
    ];
    let patterns = conditions.iter().enumerate().map(|(at, (condition, _))| {
        format!(
            "<pattern><dependencies>{condition}</dependencies>
            <files><file source=\"a\" destination=\"{at}\"/></files></pattern>"
        )
    });
    let xml = format!(
        "<config><conditionalFileInstalls><patterns>{}</patterns></conditionalFileInstalls></config>",
        patterns.collect::<String>()
    );
    let zip = world.zip(
        "Pines",
        &[("fomod/ModuleConfig.xml", xml.as_bytes()), ("a", b"")],
    );
    let package = super::Package::open(&zip, |_| true).unwrap();
    let plan = world.store.plan(&package, None, &[]).unwrap();
    for (at, (condition, expected)) in conditions.iter().enumerate() {
        assert_eq!(
            plan.files.contains_key(&at.to_string()),
            *expected,
            "{condition}"
        );
    }
}

#[test]
fn the_installer_nearest_to_the_top_counts() {
    let world = World::new();
    let xml =
        b"<config><requiredInstallFiles><file source=\"A.esp\"/></requiredInstallFiles></config>";
    let open = |files: &[(&str, &[u8])]| {
        let zip = world.zip("Pines", files);
        let package = super::Package::open(&zip, |_| true).unwrap();
        let plan = world.store.plan(&package, None, &[]).unwrap();
        let from = plan
            .files
            .values()
            .map(|(_, at)| package.files.list[*at].path.clone());
        let notes = plan
            .problems
            .into_iter()
            .map(|p| p.message)
            .collect::<String>();
        (package.kind, from.collect::<Vec<_>>(), notes)
    };
    let nested: [(&str, &[u8]); 4] = [
        ("Pines 1.0/FOMOD/moduleconfig.XML", xml),
        ("Pines 1.0/A.esp", b""),
        ("Pines 1.0/Other/fomod/ModuleConfig.xml", b"not this one"),
        ("A.esp", b"and not this one"),
    ];
    let expected = ("fomod", vec!["Pines 1.0/A.esp".to_owned()], String::new());
    assert_eq!(open(&nested), expected);

    // Several mods in one archive.
    let several: [(&str, &[u8]); 4] = [
        ("One/fomod/ModuleConfig.xml", xml),
        ("One/A.esp", b""),
        ("Two/fomod/ModuleConfig.xml", xml),
        ("Two/A.esp", b""),
    ];
    let (kind, _, notes) = open(&several);
    assert_eq!(kind, "packages");
    assert!(notes.starts_with("This archive has several mods"));
    let (kind, _, notes) = open(&[("notfomod/ModuleConfig.xml", xml), ("A.esp", b"")]);
    assert_eq!((kind, &*notes), ("plain", ""));
    // Too large to be read.
    let large = [&xml[..], &vec![b' '; super::MAX_XML as usize]].concat();
    let (kind, _, notes) = open(&[("fomod/ModuleConfig.xml", &large), ("A.esp", b"")]);
    assert!(kind == "plain" && notes.contains("damaged"));
}

#[test]
fn installers_of_the_first_format_still_work() {
    let xml = "<config><moduleName>Old</moduleName>
        <moduleDependancies><falloutDependancy version=\"9\"/></moduleDependancies>
        <optionalFileGroups><group name=\"\" type=\"selectany\"><plugins>
        <plugin name=\"A\"><files><file source=\"a\"/></files><typeDescriptor><dependancyType>
        <defaultType name=\"NotUsable\"/><patterns><pattern><dependancies>
        <dependancy file=\"Oak.esp\" state=\"Active\"/></dependancies>
        <type name=\"recommended\"/></pattern></patterns></dependancyType></typeDescriptor></plugin>
        </plugins></group></optionalFileGroups></config>";
    let mut lab = Lab::new(&["a"], xml);
    assert_eq!(lab.shown(), [": "]);
    lab.facts.files.insert("oak.esp".into(), State::Active);
    lab.facts.game = Some([1, 6, 1170, 0]);
    assert_eq!(lab.shown(), [": A"]);
    assert_eq!(lab.copied(&[]), ["a < a"]);
    assert!(lab.plan(&[]).problems[0].message.contains("Skyrim 9.0.0.0"));
}

#[test]
fn xml_has_elements_attributes_and_text() {
    let text = "\u{FEFF}<?xml version='1.0'?><!DOCTYPE a [<!ENTITY b \"<c>\">]>\n<!-- <x> -->
        <n:a one = 'It\"s' two=\"\n&lt;&#65;&#x42;&amp;amp;>\">x &amp; y<![CDATA[ <z> & ]]>&b; &
        <b/><n:b c=''><!-- -- --></n:b ></n:a >\n";
    let root = parse(text).unwrap();
    assert_eq!(root.name, "a");
    assert_eq!(root.get("one"), Some("It\"s"));
    assert_eq!(root.get("two"), Some("<AB&amp;>"));
    assert_eq!(root.get("three"), None);
    assert_eq!(root.text(), "x & y <z> & &b; &");
    assert_eq!(root.all("b").len(), 2);
    assert_eq!(root.all("b")[1].get("c"), Some(""));
    assert_eq!(root.first("b/c"), None);
}

#[test]
fn broken_xml_is_refused() {
    let nested = |depth| "<a>".repeat(depth) + &"</a>".repeat(depth);
    assert!(parse(&nested(64)).is_some());
    let deep = nested(65);
    for text in [
        "",
        "a",
        "<a>",
        "</a>",
        "</>",
        "<>",
        "<a></b>",
        "<a><b></a></b>",
        "<a/><b/>",
        "<a/></a>",
        "<a",
        "<a b>",
        "<a b=>",
        "<a b=c>",
        "<a b=\"c>",
        "<a b=\"c'/>",
        "<a =\"c\"/>",
        "<a b c=\"d\"/>",
        "<a / >",
        "< a/>",
        "<a><!-- </a>",
        "<a><![CDATA[ </a>",
        "<a/><? ",
        "<!DOCTYPE a [ ><a/>",
        &deep,
    ] {
        assert_eq!(parse(text), None, "{text}");
    }
}

/// Uses everything that the format has.
const FOREST: &str = include_str!("forest.xml");

#[test]
fn every_encoding_reads_the_same() {
    let text = FOREST
        .replace("utf-8", "UTF-16")
        .replace("Forest", "Förest");
    let wide = |unit: fn(u16) -> [u8; 2], mark: bool| {
        let mark = if mark { "\u{FEFF}" } else { "" };
        let text = mark.to_owned() + &text;
        text.encode_utf16().flat_map(unit).collect::<Vec<_>>()
    };
    let latin = |text: &str| text.chars().map(|c| c as u8).collect::<Vec<_>>();
    let files = files(&["a"]);
    for bytes in [
        text.clone().into_bytes(),
        format!("\u{FEFF}\n{text}").into_bytes(),
        wide(u16::to_le_bytes, true),
        wide(u16::to_be_bytes, true),
        wide(u16::to_le_bytes, false),
        wide(u16::to_be_bytes, false),
        latin(&text),
    ] {
        let config = config::read(&bytes, &files).unwrap();
        assert_eq!(config.name.unwrap(), "Förest");
    }
    // The dash of Windows-1252, which is a control character elsewhere.
    let dash = [
        &b"<config><moduleName>F\xF6hre \x96</moduleName><requiredInstallFiles><file source='a'/>"
            [..],
        b"</requiredInstallFiles></config>",
    ]
    .concat();
    assert_eq!(
        config::read(&dash, &files).unwrap().name.unwrap(),
        "Föhre –"
    );
    let info = info(&wide_info());
    assert_eq!(info.name.as_deref(), Some("Oak & Pine"));
    assert_eq!(info.version.as_deref(), Some("1.2"));
    assert_eq!(info.author.as_deref(), Some("A B"));
    assert_eq!(info.website, None);
    assert_eq!(info.description.as_deref(), Some("One\nTwo"));
}
fn wide_info() -> Vec<u8> {
    let text = "\u{FEFF}<?xml version='1.0' encoding='utf-8'?><fomod><Name> Oak &amp; Pine</Name><Author>A\tB</Author><version MachineVersion='1.2.0'>1.2</version><Website/><Description>One\r\nTwo</Description></fomod>";
    text.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

#[test]
fn a_hostile_installer_is_refused_quickly() {
    let files = files(&["a"]);
    let read = |xml: &str| config::read(xml.as_bytes(), &files);
    // Something that is fine follows, so that only the hostile part can be the reason.
    let with = |inner: &str| {
        let fine = "<requiredInstallFiles><file source=\"a\"/></requiredInstallFiles>";
        format!("<config>{inner}{fine}</config>")
    };
    let mut laughs = String::from("<!DOCTYPE config [<!ENTITY a0 \"ha\">");
    for i in 1..20 {
        laughs += &format!("<!ENTITY a{i} \"{}\">", format!("&a{};", i - 1).repeat(10));
    }
    laughs += "]>";
    let laughs = read(&(laughs + &with("<moduleName>&a19;</moduleName>")));
    assert_eq!(laughs.unwrap().name.unwrap(), "&a19;", "stays what it is");
    let deep = |tag: &str, n: usize| format!("<{tag}>").repeat(n) + &format!("</{tag}>").repeat(n);
    let nested = |n| {
        with(&format!(
            "<moduleDependencies>{}</moduleDependencies>",
            deep("dependencies", n)
        ))
    };
    assert!(read(&nested(60)).is_some());
    assert!(read(&nested(100_000)).is_none());
    assert!(read(&with(&"<a/>".repeat(2_000_000))).is_some());
    let long = "x".repeat(8 << 20);
    let huge = read(&format!("<config name=\"{long}\"><requiredInstallFiles><file source=\"{long}\" destination=\"{long}\"/></requiredInstallFiles></config>"));
    let plan = evaluate(&huge.unwrap(), &files, &Facts::default(), &[]).unwrap();
    assert!(plan.files.is_empty());
    let empty = "<config><moduleName>Oak</moduleName></config>";
    let nothing = [
        "", "\u{FEFF}", "<?xml ", "\0", "\0\0\0", "x", "<config>", empty,
    ];
    for nothing in nothing {
        assert!(read(nothing).is_none());
    }
}

#[test]
fn no_change_to_an_installer_makes_it_panic() {
    let paths = [
        "fomod/main.png",
        "00 Core/Oak.esp",
        "2K/textures/a.dds",
        "4K/textures/a.dds",
        "Patches/Pine.esp",
    ];
    let files = files(&paths);
    let run = |bytes: &[u8]| {
        info(bytes);
        if let Some(config) = config::read(bytes, &files) {
            let _ = evaluate(&config, &files, &Facts::default(), &[]);
        }
    };
    let sample = FOREST.as_bytes();
    assert_eq!(config::read(sample, &files).unwrap().steps.len(), 3);
    let wide: Vec<_> = FOREST.encode_utf16().flat_map(u16::to_le_bytes).collect();
    std::thread::scope(|scope| {
        for part in 0..4 {
            let (run, wide) = (&run, &wide);
            scope.spawn(move || {
                for end in (part..sample.len()).step_by(4) {
                    run(&sample[..end]);
                    let mut changed = sample.to_vec();
                    let bytes = [[b'<', changed[end] ^ 1], [b'"', 0xFF]];
                    for byte in bytes[end / 4 % 2] {
                        changed[end] = byte;
                        run(&changed);
                    }
                }
                for end in (part..wide.len()).step_by(28) {
                    run(&wide[..end]);
                }
            });
        }
    });
}
