//! Every mod here is made up.
use super::{xml::parse, *};
use crate::{
    launcher::fixture,
    plugins::tests::{off, on, plugin, World},
    Row,
};
use serde_json::{json, to_value};
use std::{fs, path::PathBuf};
use GroupKind::*;

const CONFIG: &str = "fomod/ModuleConfig.xml";

fn config(inside: &str) -> String {
    format!("<?xml version=\"1.0\"?>\n<config><moduleName>Pines</moduleName>{inside}</config>")
}
fn page(name: &str, visible: &str, groups: &str) -> String {
    format!(
        "<installStep name=\"{name}\"><visible>{visible}</visible>
        <optionalFileGroups order=\"Explicit\">{groups}</optionalFileGroups></installStep>"
    )
}
fn pages(pages: &[String]) -> String {
    let pages = pages.concat();
    config(&format!(
        "<installSteps order=\"Explicit\">{pages}</installSteps>"
    ))
}
fn group(kind: &str, options: &str) -> String {
    format!(
        "<group name=\"{kind}\" type=\"Select{kind}\">
        <plugins order=\"Explicit\">{options}</plugins></group>"
    )
}
fn option(name: &str, kind: &str, inside: &str) -> String {
    format!(
        "<plugin name=\"{name}\">{inside}
        <typeDescriptor><type name=\"{kind}\"/></typeDescriptor></plugin>"
    )
}
fn choose(step: usize, group: usize, options: &[usize]) -> Choice {
    let options = options.to_vec();
    Choice {
        step,
        group,
        options,
    }
}

/// Opens the installer of a ZIP. Every other file in it holds its own name.
fn open(config: &str, files: &[&str]) -> Installer {
    let mut all = vec![(CONFIG, config.as_bytes())];
    all.extend(files.iter().map(|name| (*name, name.as_bytes())));
    let world = World::new();
    let zip = world.zip("Pines", &all);
    Installer::read(&zip).unwrap().unwrap().0
}

/// The pages with the options that are on.
fn shown(installer: &Installer, choices: &[Choice]) -> Vec<String> {
    let wizard = installer.wizard(choices).unwrap();
    let page = |page: &Page| {
        let options = page.groups.iter().flat_map(|group| &group.options);
        let on = options.filter(|option| option.on).map(|o| o.name.as_str());
        format!("{}: {}", page.name, on.collect::<Vec<_>>().join(", "))
    };
    wizard.pages.iter().map(page).collect()
}

/// The files to import with where they come from.
fn copied(installer: &Installer, choices: &[Choice]) -> Vec<String> {
    let (_, items) = installer.decide(choices).unwrap();
    let (places, _) = installer.place(items).unwrap();
    let source = |at: usize| &installer.entries[at].path;
    let files = places.values();
    files
        .map(|(path, at)| format!("{path} < {}", source(*at)))
        .collect()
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

/// One of everything that a config can have.
fn everything() -> String {
    let needs =
        "<fileDependency file=\"Need.esm\" state=\"Active\"/><gameDependency version=\"1.5\"/>";
    let kind = "<typeDescriptor><dependencyType><defaultType name=\"Optional\"/><patterns><pattern>
        <dependencies operator=\"Or\"><flagDependency flag=\"size\" value=\"2K\"/>
        <dependencies><fileDependency file=\"Moss.esp\" state=\"Missing\"/></dependencies>
        </dependencies><type name=\"Recommended\"/></pattern></patterns></dependencyType></typeDescriptor>";
    let size = "<description>Größe &amp; more</description><image path=\"fomod\\a.png\"/>
        <conditionFlags><flag name=\"size\">2K</flag></conditionFlags>
        <files><folder source=\"2K\" destination=\"\" priority=\"1\"/></files>";
    let option =
        format!("<plugin name=\"Moss\"><files><file source=\"Moss.esp\"/></files>{kind}</plugin>");
    let groups =
        group("ExactlyOne", &self::option("2K", "Optional", size)) + &group("Any", &option);
    config(&format!(
        "<moduleImage path=\"fomod/a.png\"/><moduleDependencies operator=\"And\">{needs}</moduleDependencies>
        <requiredInstallFiles><file source=\"Read me.txt\" destination=\"Docs\\\"/></requiredInstallFiles>
        <installSteps order=\"Ascending\">{}</installSteps>
        <conditionalFileInstalls><patterns><pattern><dependencies>
        <flagDependency flag=\"size\" value=\"2K\"/></dependencies>
        <files><folder source=\"Extra\" destination=\"Data\"/></files></pattern></patterns>
        </conditionalFileInstalls>",
        page("Size", "<flagDependency flag=\"none\" value=\"\"/>", &groups)
    ))
}
const FILES: [&str; 6] = [
    "2K/Tree.dds",
    "Extra/Tree.nif",
    "fomod/a.png",
    "Moss.esp",
    "Pine/",
    "Read me.txt",
];

#[test]
fn a_page_gets_all_it_needs() {
    let installer = open(&everything(), &FILES);
    let expected = json!({
        "name": "Pines",
        "image": "fomod/a.png",
        "unmet": "Need.esm turned on",
        "pages": [{"step": 0, "name": "Size", "groups": [
            {"name": "ExactlyOne", "kind": "exactlyOne", "complete": true, "options": [
                {"name": "2K", "description": "Größe & more", "image": "fomod/a.png",
                 "kind": "optional", "on": true, "locked": false, "fits": [], "lacks": []}]},
            {"name": "Any", "kind": "any", "complete": true, "options": [
                {"name": "Moss", "description": "", "image": null,
                 "kind": "recommended", "on": true, "locked": false, "fits": [], "lacks": []}]}]}],
        "ready": true,
        "files": 4,
        "bytes": FILES[0].len() + FILES[1].len() + FILES[3].len() + FILES[5].len(),
        "missing": []
    });
    assert_eq!(to_value(installer.wizard(&[]).unwrap()).unwrap(), expected);
    let files = [
        "Docs/Read me.txt < Read me.txt",
        "Moss.esp < Moss.esp",
        "Tree.dds < 2K/Tree.dds",
        "Tree.nif < Extra/Tree.nif",
    ];
    assert_eq!(copied(&installer, &[]), files);

    // There is something to copy, but this group still needs an option.
    let wizard = installer.wizard(&[choose(0, 0, &[])]).unwrap();
    assert!(!wizard.ready && wizard.files > 0);
}

/// Cutting it short and leaving out single characters gives broken and odd ones, but no crash.
#[test]
fn any_config_is_either_read_or_refused() {
    let whole = everything();
    let mut installer = open(&whole, &FILES);
    let mut read = 0;
    let mut check = |text: &str| {
        let Some(config) = config::read(text) else {
            return;
        };
        read += 1;
        installer.config = config;
        for choices in [vec![], vec![choose(0, 0, &[])], vec![choose(0, 1, &[0])]] {
            // Only its names and choices can be wrong now.
            if let Err(failure) = installer.wizard(&choices) {
                let expected = ["INVALID_CHOICES", "UNSAFE_ENTRY"];
                assert!(expected.contains(&failure.code), "{failure:?} {text}");
            }
        }
    };
    for (at, c) in whole.char_indices() {
        check(&whole[..at]);
        check(&[&whole[..at], &whole[at + c.len_utf8()..]].concat());
    }
    assert!(read > 500, "{read}");
}

#[test]
fn a_config_can_have_any_usual_encoding() {
    let text = config("").replace("Pines", "Föhren – 樹");
    let wide = |unit: fn(u16) -> [u8; 2]| text.encode_utf16().flat_map(unit).collect::<Vec<_>>();
    let (little, big) = (wide(u16::to_le_bytes), wide(u16::to_be_bytes));
    for bytes in [
        text.clone().into_bytes(),
        [b"\xEF\xBB\xBF", text.as_bytes()].concat(),
        [&b"\xFF\xFE"[..], &little].concat(),
        [&b"\xFE\xFF"[..], &big].concat(),
        little,
        big,
    ] {
        let config = config::read(&config::decode(&bytes)).unwrap();
        assert_eq!(config.name, "Föhren – 樹");
    }
    let old = config("").replace("Pines", "F?hren ?");
    let mut old = old.into_bytes();
    let at = old.windows(2).position(|w| w == b"F?").unwrap();
    (old[at + 1], old[at + 7]) = (0xF6, 0x96);
    let config = config::read(&config::decode(&old)).unwrap();
    assert_eq!(config.name, "Föhren –");
}

#[test]
fn lists_are_sorted_by_name_unless_they_say_otherwise() {
    let steps = |order: &str| {
        let any = |names: [&str; 3]| {
            let options = names.map(|name| option(name, "Required", ""));
            group("Any", &options.concat())
        };
        let steps = [
            page("b", "", &any(["2", "10", "1"])),
            page("C", "", &any(["é", "B", "a"])),
            page("a", "", ""),
        ];
        let text = pages(&steps).replace("order=\"Explicit\"", order);
        shown(&open(&text, &[]), &[])
    };
    let ascending = ["C: B, a, é", "a: ", "b: 1, 10, 2"];
    let explicit = ["b: 2, 10, 1", "C: é, B, a", "a: "];
    assert_eq!(steps("order=\"Ascending\""), ascending);
    assert_eq!(steps(""), ascending);
    assert_eq!(
        steps("order=\"Descending\""),
        ["b: 2, 10, 1", "a: ", "C: é, a, B"]
    );
    assert_eq!(steps("order=\"Explicit\""), explicit);
    assert_eq!(steps("order=\"\""), explicit);
}

/// The letters stand for the kinds of the options: Required, recommended, optional, could be
/// usable and not usable. In the result, an option is on (x) or off (-). A capital X and = stand
/// for the same in an option that is locked. A group with an ! is not complete.
fn states(group: GroupKind, kinds: &str, choice: Option<&[usize]>) -> String {
    states_with(group, kinds, &vec![Fit::Unknown; kinds.len()], choice)
}
fn states_with(group: GroupKind, kinds: &str, fits: &[Fit], choice: Option<&[usize]>) -> String {
    let kind = |letter| match letter {
        'R' => OptionKind::Required,
        'r' => OptionKind::Recommended,
        'o' => OptionKind::Optional,
        'c' => OptionKind::CouldBeUsable,
        'n' => OptionKind::NotUsable,
        other => panic!("{other}"),
    };
    let kinds: Vec<_> = kinds.chars().map(kind).collect();
    let on = group.select(&kinds, fits, choice);
    let state = |state: (&bool, bool)| match state {
        (true, true) => 'X',
        (false, true) => '=',
        (true, false) => 'x',
        (false, false) => '-',
    };
    let mut text: String = on.iter().zip(group.locked(&kinds)).map(state).collect();
    if !group.is_complete(&kinds, &on) {
        text.push('!');
    }
    text
}

#[test]
fn groups_start_with_what_the_mod_recommends() {
    for (group, kinds, expected) in [
        (ExactlyOne, "ooo", "x--"),
        (ExactlyOne, "orr", "-x-"),
        (ExactlyOne, "nco", "=-x"),
        (ExactlyOne, "nc", "=x"),
        (ExactlyOne, "nn", "=="),
        (ExactlyOne, "", ""),
        (ExactlyOne, "roR", "==X"),
        (AtMostOne, "oco", "---"),
        (AtMostOne, "orr", "-x-"),
        (AtMostOne, "rR", "=X"),
        (AtLeastOne, "oo", "x-"),
        (AtLeastOne, "cor", "--x"),
        (AtLeastOne, "rRrn", "xXx="),
        (AtLeastOne, "n", "="),
        (Any, "oRrcn", "-Xx-="),
        (All, "orn", "XXX"),
    ] {
        assert_eq!(states(group, kinds, None), expected, "{group:?} {kinds}");
    }
}

#[test]
fn a_profile_only_decides_what_the_mod_leaves_open() {
    use Fit::*;
    for (group, kinds, fits, expected) in [
        (Any, "ooo", [Made(1), Hinted, Lacking], "x--"),
        (Any, "cnR", [Made(1), Made(1), Lacking], "-=X"),
        (Any, "roo", [Lacking, Unknown, Made(2)], "x-x"),
        (AtLeastOne, "ooo", [Lacking, Unknown, Hinted], "--x"),
        (AtLeastOne, "ooo", [Unknown, Made(1), Made(1)], "-xx"),
        (AtMostOne, "ooo", [Hinted, Hinted, Hinted], "---"),
        (AtMostOne, "ooo", [Hinted, Made(1), Made(1)], "-x-"),
        (AtMostOne, "oor", [Made(1), Made(1), Unknown], "--x"),
        (ExactlyOne, "ooo", [Made(1), Made(2), Unknown], "-x-"),
        (ExactlyOne, "roo", [Lacking, Made(2), Unknown], "x--"),
        (ExactlyOne, "ooo", [Lacking, Unknown, Hinted], "--x"),
        (ExactlyOne, "ooo", [Lacking, Unknown, Unknown], "-x-"),
        (ExactlyOne, "ooo", [Lacking, Lacking, Lacking], "x--"),
        (ExactlyOne, "con", [Made(1), Lacking, Made(1)], "-x="),
        (ExactlyOne, "ccn", [Unknown, Hinted, Made(1)], "-x="),
        (ExactlyOne, "ooR", [Made(1), Unknown, Lacking], "==X"),
    ] {
        let start = states_with(group, kinds, &fits, None);
        assert_eq!(start, expected, "{group:?} {kinds} {fits:?}");
        // It never changes what someone chose.
        for choice in [&[][..], &[0], &[1], &[0, 2]] {
            let usual = states(group, kinds, Some(choice));
            if !choice.iter().any(|&at| &kinds[at..=at] == "n") {
                assert_eq!(states_with(group, kinds, &fits, Some(choice)), usual);
            }
        }
    }
}

#[test]
fn choices_count_as_far_as_the_mod_allows() {
    for (group, kinds, choice, expected) in [
        (ExactlyOne, "ro", &[1][..], "-x"),
        (ExactlyOne, "ro", &[], "--!"),
        (ExactlyOne, "ro", &[0, 1], "xx!"),
        (ExactlyOne, "oRo", &[0], "=X="),
        // Something ruled this one out after it was chosen.
        (ExactlyOne, "orn", &[2], "-x="),
        (AtMostOne, "ro", &[], "--"),
        (AtMostOne, "ro", &[1], "-x"),
        (AtMostOne, "oo", &[0, 1], "xx!"),
        (AtLeastOne, "roo", &[], "---!"),
        (AtLeastOne, "roo", &[1, 2], "-xx"),
        (AtLeastOne, "Ro", &[], "X-"),
        (Any, "rRo", &[], "-X-"),
        (Any, "rRo", &[2, 2], "-Xx"),
        (All, "oo", &[], "XX"),
    ] {
        let states = states(group, kinds, Some(choice));
        assert_eq!(states, expected, "{group:?} {kinds} {choice:?}");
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
    for group in [ExactlyOne, AtMostOne, AtLeastOne, Any, All] {
        for list in &lists {
            let start = states(group, list, None);
            assert!(!start.ends_with('!'), "{group:?} {list}");
            for chosen in 0..1_usize << list.len() {
                let chosen: Vec<_> = (0..list.len()).filter(|at| chosen >> at & 1 == 1).collect();
                let after = states(group, list, Some(&chosen));
                for (before, after) in start.chars().zip(after.chars()) {
                    let locked = "X=".contains(before) || "X=".contains(after);
                    assert!(!locked || before == after, "{group:?} {list} {chosen:?}");
                }
            }
        }
    }
}

#[test]
fn choices_count_for_everything_after_them() {
    let flag = |value| {
        format!(
            "<conditionFlags><flag name=\"size\">{value}</flag></conditionFlags>
            <files><folder source=\"{value}\" destination=\"\"/></files>"
        )
    };
    let large = "<flagDependency flag=\"size\" value=\"2K\"/>";
    let sizes = option("1K", "Recommended", &flag("1K")) + &option("2K", "Optional", &flag("2K"));
    // A later group on the same page depends on the size, too.
    let bark = option("Bark", "", "<files><file source=\"Bark.dds\"/></files>").replace(
        "<type name=\"\"/>",
        &format!(
            "<dependencyType><defaultType name=\"NotUsable\"/><patterns><pattern><dependencies>
            {large}</dependencies><type name=\"Required\"/></pattern></patterns></dependencyType>"
        ),
    );
    let moss = "<conditionFlags><flag name=\"moss\">On</flag></conditionFlags>
        <files><file source=\"Moss.esp\"/></files>";
    let extras = option("Moss", "Optional", moss)
        + &option(
            "Snow",
            "Optional",
            "<files><file source=\"Snow.esp\"/></files>",
        );
    let steps = pages(&[
        page(
            "Size",
            "",
            &(group("ExactlyOne", &sizes) + &group("Any", &bark)),
        ),
        page("Extras", large, &group("ExactlyOne", &extras)),
        page("End", "<flagDependency flag=\"moss\" value=\"On\"/>", ""),
    ]);
    let patch = |dependencies: &str, name: &str| {
        format!(
            "<pattern><dependencies>{dependencies}</dependencies>
            <files><file source=\"{name}\"/></files></pattern>"
        )
    };
    let patches = patch(
        "<flagDependency flag=\"moss\" value=\"On\"/>",
        "Moss patch.esp",
    ) + &patch("<flagDependency flag=\"moss\" value=\"\"/>", "Plain.esp");
    let text = steps.replace(
        "</config>",
        &format!(
            "<conditionalFileInstalls><patterns>{patches}</patterns></conditionalFileInstalls></config>"
        ),
    );
    let files = [
        "1K/Tree.dds",
        "2K/Tree.dds",
        "Bark.dds",
        "Moss.esp",
        "Moss patch.esp",
        "Plain.esp",
        "Snow.esp",
    ];
    let installer = open(&text, &files);

    assert_eq!(shown(&installer, &[]), ["Size: 1K"]);
    let small = ["Plain.esp < Plain.esp", "Tree.dds < 1K/Tree.dds"];
    assert_eq!(copied(&installer, &[]), small);

    let size = choose(0, 0, &[1]);
    let large = std::slice::from_ref(&size);
    assert_eq!(
        shown(&installer, large),
        ["Size: 2K, Bark", "Extras: Moss", "End: "]
    );
    assert_eq!(
        copied(&installer, large),
        [
            "Bark.dds < Bark.dds",
            "Moss patch.esp < Moss patch.esp",
            "Moss.esp < Moss.esp",
            "Tree.dds < 2K/Tree.dds",
        ]
    );
    let snow = choose(1, 0, &[1]);
    let both = [snow.clone(), size];
    assert_eq!(shown(&installer, &both), ["Size: 2K, Bark", "Extras: Snow"]);
    assert_eq!(
        copied(&installer, &both),
        [
            "Bark.dds < Bark.dds",
            "Plain.esp < Plain.esp",
            "Snow.esp < Snow.esp",
            "Tree.dds < 2K/Tree.dds",
        ]
    );
    // The page with this choice is not there, so its choice does nothing.
    assert_eq!(shown(&installer, &[snow.clone()]), ["Size: 1K"]);
    assert_eq!(copied(&installer, &[snow]), small);

    for unknown in [choose(3, 0, &[]), choose(0, 2, &[]), choose(0, 0, &[2])] {
        assert_eq!(installer.wizard(&[unknown]).unwrap_err().code, UNFIT.code);
    }
}

#[test]
fn items_go_where_the_mod_wants_them() {
    let required = |items: &str| {
        let text = format!("<requiredInstallFiles>{items}</requiredInstallFiles>");
        let files = [
            "Core/Pines.esp",
            "Core/Meshes/Tree.nif",
            "Core/Data/Textures/Bark.dds",
            "Core/Empty/",
            "Core 2/Pines.esp",
            "Nothing/",
        ];
        open(&config(&text), &files)
    };
    for (item, expected) in [
        (
            r#"<folder source="Core" destination=""/>"#,
            &[
                "Meshes/Tree.nif < Core/Meshes/Tree.nif",
                "Pines.esp < Core/Pines.esp",
                "Textures/Bark.dds < Core/Data/Textures/Bark.dds",
            ][..],
        ),
        (
            r#"<folder source="core\meshes\" destination="Data\Trees\Old"/>"#,
            &["Trees/Old/Tree.nif < Core/Meshes/Tree.nif"],
        ),
        (
            r#"<folder source="Core/Meshes"/>"#,
            &["Core/Meshes/Tree.nif < Core/Meshes/Tree.nif"],
        ),
        (
            r#"<folder source="./Core//Meshes" destination="./"/>"#,
            &["Tree.nif < Core/Meshes/Tree.nif"],
        ),
        (
            r#"<file source="Core\PINES.esp" destination="Trees.esp"/>"#,
            &["Trees.esp < Core/Pines.esp"],
        ),
        (
            r#"<file source="Core\PINES.esp" destination=""/>"#,
            &["Pines.esp < Core/Pines.esp"],
        ),
        (
            r#"<file source="Core\Pines.esp" destination="."/>"#,
            &["Pines.esp < Core/Pines.esp"],
        ),
        (
            r#"<file source="Core\Pines.esp" destination="Old\"/>"#,
            &["Old/Pines.esp < Core/Pines.esp"],
        ),
        (
            r#"<file source="Core\Pines.esp"/>"#,
            &["Core/Pines.esp < Core/Pines.esp"],
        ),
        // These copy nothing, and only a source that is not there is worth a message.
        (r#"<folder source="Nothing" destination=""/>"#, &[]),
        (r#"<file source="" destination="A.esp"/>"#, &[]),
        (r#"<file destination="A.esp"/><readme source="Core"/>"#, &[]),
    ] {
        let installer = required(item);
        assert_eq!(copied(&installer, &[]), expected, "{item}");
        let missing = installer.wizard(&[]).unwrap().missing;
        assert_eq!(missing, [""; 0], "{item}");
    }
    let twice = r#"<file source="Core/Gone.esp"/><folder source="gone\" destination=""/>"#;
    let wizard = required(&twice.repeat(2)).wizard(&[]).unwrap();
    assert_eq!(wizard.missing, ["Core/Gone.esp", "gone"]);
    assert!(!wizard.ready);
}

#[test]
fn the_highest_priority_and_then_the_last_file_wins() {
    let files = ["a.txt", "b.txt", "c.txt", "d.txt"];
    let item = |source: &str, priority: &str, more: &str| {
        format!("<file source=\"{source}.txt\" destination=\"X\" priority=\"{priority}\" {more}/>")
    };
    let winner = |required: String, chosen: &str, extra: String| {
        let steps = pages(&[page(
            "",
            "",
            &group("Any", &option("", "Recommended", chosen)),
        )]);
        let text = steps.replace(
            "</moduleName>",
            &format!("</moduleName><requiredInstallFiles>{required}</requiredInstallFiles>"),
        );
        let extra = format!(
            "<conditionalFileInstalls><patterns><pattern><dependencies/><files>{extra}</files>
            </pattern></patterns></conditionalFileInstalls></config>"
        );
        let copied = copied(&open(&text.replace("</config>", &extra), &files), &[]);
        assert_eq!(copied.len(), 1);
        copied[0].replace("X < ", "")
    };
    let chosen = |items: String| format!("<files>{items}</files>");
    let none = String::new;
    // The document has the files that depend on conditions at its end.
    let all = || {
        (
            item("a", "0", ""),
            chosen(item("b", "0", "")),
            item("c", "", ""),
        )
    };
    let (required, option, extra) = all();
    assert_eq!(winner(required, &option, extra), "c.txt");
    let (required, option, _) = all();
    assert_eq!(winner(required, &option, item("c", "-1", "")), "b.txt");
    let (_, option, extra) = all();
    assert_eq!(winner(item("a", "1", ""), &option, extra), "a.txt");
    let list = item("a", "2", "") + &item("d", "10", "") + &item("b", "2", "");
    assert_eq!(winner(none(), &chosen(list), none()), "d.txt");
    let list = item("d", "x", "") + &item("a", "0", "");
    assert_eq!(winner(none(), &chosen(list), none()), "a.txt");

    // A page can show its options in another order than the document has them.
    let options = self::option("Z", "Recommended", &chosen(item("a", "0", "")))
        + &self::option("A", "Recommended", &chosen(item("b", "0", "")));
    let sorted = group("Any", &options).replace("Explicit", "Ascending");
    let installer = open(&pages(&[page("", "", &sorted)]), &files);
    assert_eq!(shown(&installer, &[]), [": A, Z"]);
    assert_eq!(copied(&installer, &[]), ["X < b.txt"]);
}

#[test]
fn some_items_come_along_without_their_option() {
    let items = |name: &str| {
        format!(
            "<files><file source=\"a\" destination=\"{name} chosen\"/>
            <file source=\"a\" destination=\"{name} always\" alwaysInstall=\"true\"/>
            <file source=\"a\" destination=\"{name} usable\" installIfUsable=\"1\"/></files>"
        )
    };
    let options = option("On", "Recommended", &items("On"))
        + &option("Off", "Optional", &items("Off"))
        + &option("No", "NotUsable", &items("No"));
    let hidden = page(
        "Hidden",
        "<flagDependency flag=\"never\" value=\"1\"/>",
        &group("All", &option("Hidden", "Optional", &items("Hidden"))),
    );
    let installer = open(
        &pages(&[page("", "", &group("Any", &options)), hidden]),
        &["a"],
    );
    let names = copied(&installer, &[]);
    let names: Vec<_> = names.iter().map(|name| name.replace(" < a", "")).collect();
    assert_eq!(
        names,
        [
            "Hidden always",
            "Hidden usable",
            "No always",
            "Off always",
            "Off usable",
            "On always",
            "On chosen",
            "On usable",
        ]
    );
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
    let both = |operator: &str, parts: [String; 2]| {
        format!(
            "<dependencies operator=\"{operator}\">{}</dependencies>",
            parts.concat()
        )
    };
    let met = || game("1");
    let unmet = || game("9");
    let conditions = [
        // Whether each one holds with the profile, and whether it does without one.
        (file("on.ESP", "Active"), true, false),
        (file("Data\\On.esp", "Active"), true, false),
        (file("On.esp", "Inactive"), false, false),
        (file("On.esp", "Missing"), false, true),
        (file("Off.esp", "Active"), false, false),
        (file("Off.esp", "inactive"), true, false),
        (file("Skyrim.esm", "Active"), true, false),
        (file("None.esp", "Active"), false, false),
        (file("None.esp", "Inactive"), false, false),
        (file("None.esp", "Missing"), true, true),
        (file("meshes/On.esp", "Missing"), true, true),
        (file("meshes/Deep.esp", "Active"), true, false),
        (file("skse\\some.dll", "Active"), true, false),
        (file("SKSE/Some.dll", "Missing"), false, true),
        (file("Game.ini", "Active"), true, false),
        (file("../SkyrimSE.exe", "Active"), false, false),
        (file("../SkyrimSE.exe", "Missing"), true, true),
        (game("1.5.97.0"), true, true),
        (game("1.6.1170"), true, true),
        (game("1.6.1170.1"), false, false),
        (game("1.10"), false, false),
        ("<skseDependency version=\"99\"/>".to_owned(), true, true),
        (both("And", [met(), met()]), true, true),
        (both("And", [met(), unmet()]), false, false),
        (both("", [met(), unmet()]), false, false),
        (both("Or", [unmet(), met()]), true, true),
        (both("Or", [unmet(), unmet()]), false, false),
        ("<dependencies operator=\"Or\"/>".to_owned(), true, true),
    ];
    let patterns = conditions.iter().enumerate().map(|(at, (condition, ..))| {
        format!(
            "<pattern><dependencies>{condition}</dependencies>
            <files><file source=\"a\" destination=\"{at}\"/></files></pattern>"
        )
    });
    let text = config(&format!(
        "<moduleDependencies>{}{}{}{}{}</moduleDependencies>
        <conditionalFileInstalls><patterns>{}</patterns></conditionalFileInstalls>",
        met(),
        unmet(),
        file("Off.esp", "Active"),
        both(
            "Or",
            [file("On.esp", "Inactive"), file("On.esp", "Missing")]
        ),
        "<flagDependency flag=\"a\" value=\"b\"/>",
        patterns.collect::<String>()
    ));
    let zip = world.zip("Pines", &[(CONFIG, text.as_bytes()), ("a", b"")]);

    let target = world.target();
    let with = world.store.installer(&zip, Some(&target)).unwrap().unwrap();
    let without = world.store.installer(&zip, None).unwrap().unwrap();
    let holds = |installer| {
        let copied = copied(installer, &[]);
        move |at: usize| copied.contains(&format!("{at} < a"))
    };
    let (in_profile, alone) = (holds(&with), holds(&without));
    for (at, (condition, expected, without_profile)) in conditions.iter().enumerate() {
        assert_eq!(in_profile(at), *expected, "{condition}");
        assert_eq!(alone(at), *without_profile, "{condition}");
    }
    assert_eq!(
        with.wizard(&[]).unwrap().unmet.unwrap(),
        "Skyrim 9.0.0.0 or newer, Off.esp turned on, On.esp turned off or no On.esp, a set to b"
    );
    // Nothing keeps an option from someone whose version of the game is not known.
    let mut unknown = without;
    unknown.game = None;
    let newer = conditions.iter().position(|c| c.0 == game("1.6.1170.1"));
    let newer = format!("{} < a", newer.unwrap());
    assert!(copied(&unknown, &[]).contains(&newer));
}

#[test]
fn unsafe_and_endless_installers_are_refused() {
    let code = |installer: &Installer| installer.wizard(&[]).unwrap_err().code;
    let items = |items: &str, files: &[&str]| {
        let text = format!("<requiredInstallFiles>{items}</requiredInstallFiles>");
        open(&config(&text), files)
    };
    for to in [
        "../a.dll",
        "..\\..\\a.dll",
        "C:\\a.dll",
        "a/../b",
        "con.txt",
        "a?",
        "Data",
    ] {
        let item = format!("<file source=\"a\" destination=\"{to}\"/>");
        let expected = if to == "Data" {
            None
        } else {
            Some("UNSAFE_ENTRY")
        };
        let result = items(&item, &["a"]).wizard(&[]);
        assert_eq!(result.err().map(|failure| failure.code), expected, "{to}");
    }
    let clash = r#"<file source="a" destination="b"/><file source="a" destination="B/c"/>"#;
    assert_eq!(code(&items(clash, &["a"])), "UNSAFE_ENTRY");

    let names: Vec<_> = (0..2_000).map(|n| format!("a/{n}")).collect();
    let names: Vec<_> = names.iter().map(String::as_str).collect();
    let folders: Vec<_> = names.iter().map(|name| format!("{name}/")).collect();
    let folders: Vec<_> = folders.iter().map(String::as_str).chain(["b"]).collect();
    let same = "<folder source=\"a\" destination=\"\"/>";
    let copies = |count| (0..count).map(|n| format!("<folder source=\"a\" destination=\"{n}\"/>"));
    assert_eq!(
        items(&same.repeat(100), &names).wizard(&[]).unwrap().files,
        2_000
    );
    assert_eq!(code(&items(&same.repeat(101), &names)), "ZIP_LIMIT");
    assert_eq!(code(&items(&same.repeat(101), &folders)), "ZIP_LIMIT");
    let most: String = copies(25).collect();
    assert_eq!(items(&most, &names).wizard(&[]).unwrap().files, 50_000);
    let more: String = copies(26).collect();
    assert_eq!(code(&items(&more, &names)), "ZIP_LIMIT");

    let twice = r#"<file source="a" destination="b"/><file source="a" destination="c"/>"#;
    let mut large = items(twice, &["a"]);
    large.entries[0].bytes = unpack::MAX_EXPANDED / 2;
    assert_eq!(large.wizard(&[]).unwrap().bytes, unpack::MAX_EXPANDED);
    large.entries[0].bytes += 1;
    assert_eq!(code(&large), "ZIP_LIMIT");
}

#[test]
fn an_installer_is_found_below_folders_and_never_run() {
    let world = World::new();
    let text = config("<requiredInstallFiles><file source=\"A.esp\"/></requiredInstallFiles>");
    let text = text.as_bytes();
    let read = |files: &[(&str, &[u8])]| -> Result<_> {
        let read = Installer::read(&world.zip("Pines", files))?;
        Ok(read.map(|(installer, _)| installer))
    };
    let nested: [(&str, &[u8]); 4] = [
        ("Pines 1.0/FOMOD/moduleconfig.XML", text),
        ("Pines 1.0/A.esp", b""),
        ("Pines 1.0/Other/fomod/ModuleConfig.xml", b"not this one"),
        ("A.esp", b"and not this one"),
    ];
    let installer = read(&nested).unwrap().unwrap();
    assert_eq!(copied(&installer, &[]), ["A.esp < Pines 1.0/A.esp"]);

    let several: [(&str, &[u8]); 2] = [
        ("One/fomod/ModuleConfig.xml", text),
        ("Two/fomod/ModuleConfig.xml", text),
    ];
    let without: [(&str, &[u8]); 3] = [
        ("A.esp", b""),
        ("fomod/info.xml", b"<fomod/>"),
        ("notfomod/ModuleConfig.xml", text),
    ];
    for files in [&several[..], &without] {
        assert!(read(files).unwrap().is_none());
    }
    let large = [text, &vec![b' '; LARGEST_CONFIG as usize]].concat();
    for (files, expected) in [
        ([("fomod/script.cs", &b"class Script"[..])], SCRIPT),
        ([(CONFIG, b"<config>")], UNREADABLE),
        ([(CONFIG, b"<fomod/>")], UNREADABLE),
        ([(CONFIG, &large)], UNREADABLE),
    ] {
        assert_eq!(read(&files).unwrap_err().code, expected.code);
    }
    for (from, to) in [("Any", "Some"), ("type=", "kind=")] {
        let odd = pages(&[page("", "", &group("Any", ""))]);
        assert!(config::read(&odd).is_some());
        assert!(config::read(&odd.replace(from, to)).is_none(), "{to}");
    }
}

#[test]
fn an_old_installer_has_all_its_options_on_one_page() {
    let groups = group(
        "selectany".strip_prefix("select").unwrap(),
        &option("A", "recommended", ""),
    );
    let text = config(&format!(
        "<optionalFileGroups>{groups}</optionalFileGroups>"
    ));
    assert_eq!(shown(&open(&text, &["a"]), &[]), [": A"]);
}

#[test]
fn only_images_come_out_of_a_zip() {
    let world = World::new();
    let large = [&b"\x89PNG"[..], &vec![0; LARGEST_IMAGE as usize]].concat();
    let files: [(&str, &[u8]); 5] = [
        ("fomod/Pine.png", b"\x89PNG and more"),
        ("fomod/Pine.jpg", b"\xFF\xD8\xFF\xE0 and more"),
        ("fomod/Pine.svg", b"<svg onload=\"\"/>"),
        ("fomod/Large.png", &large),
        ("fomod/images/", b""),
    ];
    let zip = world.zip("Pines", &files);
    assert_eq!(image(&zip, "fomod/pine.png").unwrap(), files[0].1);
    assert_eq!(image(&zip, "fomod/pine.jpg").unwrap(), files[1].1);
    for key in [
        "fomod/pine.svg",
        "fomod/large.png",
        "fomod/images",
        "none.png",
        "",
    ] {
        assert_eq!(image(&zip, key).unwrap_err().code, NO_IMAGE.code, "{key}");
    }
    let shown = |path: &str| {
        let text = config(&format!("<moduleImage path=\"{path}\"/>"));
        open(&text, &["fomod/Pine.png"]).wizard(&[]).unwrap().image
    };
    assert_eq!(shown("fomod\\pine.PNG").unwrap(), "fomod/pine.png");
    assert_eq!(shown("fomod\\gone.png"), None);
    assert_eq!(shown(""), None);
}

/// Everything in a folder of the library.
fn objects(world: &World, folder: &str) -> Vec<PathBuf> {
    let folder = world.dir.path().join("local.library").join(folder);
    let entries = fs::read_dir(folder).unwrap();
    entries.map(|entry| entry.unwrap().path()).collect()
}

/// A mod with two sizes to choose from, which share one file.
fn sizes() -> [(&'static str, Vec<u8>); 5] {
    let option = |name: &str| {
        let files = format!("<files><folder source=\"{name}\" destination=\"\"/></files>");
        option(name, "Optional", &files)
    };
    let options = option("1K") + &option("2K") + &self::option("None", "Optional", "");
    let text = pages(&[page("Size", "", &group("ExactlyOne", &options))]);
    [
        (CONFIG, text.into_bytes()),
        ("1K/Tree.dds", b"small".to_vec()),
        ("2K/Tree.dds", b"large".to_vec()),
        ("1K/Pines.esp", plugin(0, &[])),
        ("2K/Pines.esp", plugin(0, &[])),
    ]
}

#[test]
fn other_choices_make_another_version_of_the_same_zip() {
    let mut world = World::new();
    let files = sizes();
    let files: Vec<_> = files
        .iter()
        .map(|(name, b)| (*name, b.as_slice()))
        .collect();
    let zip = world.zip("Pines", &files);
    let installer = world.store.installer(&zip, None).unwrap().unwrap();
    let import = |world: &mut World, version: &str, choices: &[Choice]| {
        let details = World::details("Pines", version);
        world
            .store
            .import_chosen(&zip, details, &installer, choices, |_| true)
    };
    let large = [choose(0, 0, &[1])];
    let first = import(&mut world, "1K", &[]).unwrap();
    assert!(!first.already_imported);
    assert_eq!(
        import(&mut world, "1K", &large).unwrap_err().code,
        "VERSION_EXISTS"
    );
    let second = import(&mut world, "2K", &large).unwrap();
    let (first, second) = (first.variant_id, second.variant_id);
    assert_ne!(first, second);
    // One copy of the ZIP and of the file that both have. The installer itself is not a mod file.
    assert_eq!(objects(&world, "archives").len(), 1);
    assert_eq!(objects(&world, "blobs").len(), 3);
    let listed = |world: &World, id: &str| {
        let files = world.store.list_files(id).unwrap().into_iter();
        files
            .map(|file| (file.path, file.bytes))
            .collect::<Vec<_>>()
    };
    let esp = plugin(0, &[]).len() as u64;
    let expected = [("Pines.esp".to_owned(), esp), ("Tree.dds".to_owned(), 5)];
    assert_eq!(listed(&world, &first), expected);
    assert_eq!(listed(&world, &second), expected);

    // The same choices are the same version, whatever it is called now.
    let again = import(&mut world, "Other", &[choose(0, 0, &[0])]).unwrap();
    assert!(again.already_imported && !again.repaired);
    assert_eq!(again.variant_id, first);
    let blobs = objects(&world, "blobs");
    let is = |path: &&PathBuf, content: &[u8]| fs::read(path).unwrap() == content;
    let small = blobs.iter().find(|path| is(path, b"small")).unwrap();
    fs::write(small, "wrong").unwrap();
    assert!(import(&mut world, "1K", &[]).unwrap().repaired);
    assert_eq!(fs::read(small).unwrap(), b"small");
    assert_eq!(objects(&world, "blobs").len(), 3);

    // A profile uses it like any other mod.
    let row = |id: &str| Row {
        variant_id: id.to_owned(),
        enabled: true,
    };
    world.rows = vec![row(&second)];
    world.save();
    let plugins = world.plugins(None).unwrap();
    let source = plugins
        .iter()
        .find(|plugin| plugin.name == "Pines.esp")
        .unwrap();
    assert_eq!(source.variant_id.as_deref(), Some(second.as_str()));

    // Without the installer, everything is imported as it is.
    let details = World::details("Pines", "all");
    let all = world.store.import_zip(&zip, details, |_| true).unwrap();
    assert!(!all.already_imported);
    assert_eq!(listed(&world, &all.variant_id).len(), 5);

    // The others keep what they share with a version that goes.
    world.store.remove_version(&all.variant_id).unwrap();
    world.store.remove_version(&first).unwrap();
    assert_eq!(objects(&world, "archives").len(), 1);
    assert_eq!(objects(&world, "blobs").len(), 2);
    let kept = import(&mut world, "2K", &large).unwrap();
    assert!(kept.already_imported && !kept.repaired);
    world.rows.clear();
    world.save();
    world.store.remove_version(&second).unwrap();
    for folder in ["archives", "blobs", "staging"] {
        assert_eq!(objects(&world, folder).len(), 0, "{folder}");
    }
}

#[test]
fn an_import_that_fails_leaves_nothing_behind() {
    let mut world = World::new();
    let files = sizes();
    let files: Vec<_> = files
        .iter()
        .map(|(name, b)| (*name, b.as_slice()))
        .collect();
    let zip = world.zip("Pines", &files);
    let installer = world.store.installer(&zip, None).unwrap().unwrap();
    let mut import = |choices: &[Choice], stop: usize| {
        let mut calls = 0;
        let progress = |_| {
            calls += 1;
            calls != stop
        };
        let details = World::details("Pines", "1");
        let store = &mut world.store;
        let result = store.import_chosen(&zip, details, &installer, choices, progress);
        let code = result.err().map(|failure| failure.code);
        let left = ["archives", "blobs", "staging"].map(|folder| objects(&world, folder).len());
        (code, left)
    };
    for (choice, expected) in [
        (choose(0, 0, &[]), UNFIT),
        (choose(0, 0, &[0, 1]), UNFIT),
        (choose(1, 0, &[]), UNFIT),
        (choose(0, 0, &[2]), NOTHING),
    ] {
        assert_eq!(import(&[choice], 0), (Some(expected.code), [0; 3]));
    }
    // This includes the last moment, when everything is in place already.
    let mut stops = 0;
    while let (Some(code), left) = import(&[], stops + 1) {
        assert_eq!((code, left), ("CANCELLED", [0; 3]), "{stops}");
        stops += 1;
    }
    assert!(stops > 5, "{stops}");
}

#[test]
fn a_zip_that_changed_needs_another_look_at_its_pages() {
    let mut world = World::new();
    let files = sizes();
    let files: Vec<_> = files
        .iter()
        .map(|(name, b)| (*name, b.as_slice()))
        .collect();
    let zip = world.zip("Pines", &files);
    let installer = world.store.installer(&zip, None).unwrap().unwrap();
    let mut import = |files: &[(&str, &[u8])]| {
        world.zip("Pines", files);
        let details = World::details("Pines", "1");
        let store = &mut world.store;
        let result = store.import_chosen(&zip, details, &installer, &[], |_| true);
        result.map_err(|failure| failure.code)
    };
    let longer = [
        &files[..1],
        &[("1K/Tree.dds", &b"longer than before"[..])],
        &files[2..],
    ];
    let more = [&files[..], &[("3K/Tree.dds", b"new")]].concat();
    // Even if the ZIP lists the same names and sizes.
    let text = String::from_utf8(files[0].1.to_vec()).unwrap();
    let text = text.replace("ExactlyOne", "AtLeastOne");
    let other = [&[(CONFIG, text.as_bytes())], &files[1..]].concat();
    for changed in [&longer.concat(), &more, &other, &files[1..]] {
        assert_eq!(import(changed).unwrap_err(), CHANGED.code);
    }
    let first = import(&files).unwrap();
    assert!(!first.already_imported);

    // The same choices from another ZIP are something else, too.
    let newer = [&files[..1], &[("1K/Tree.dds", &b"newer"[..])], &files[2..]].concat();
    assert_eq!(import(&newer).unwrap_err(), "VERSION_EXISTS");
}

/// What each option says about the profile, and whether it is on.
fn advice(installer: &Installer) -> Vec<String> {
    let wizard = installer.wizard(&[]).unwrap();
    let groups = wizard.pages.iter().flat_map(|page| &page.groups);
    let list = |names: &BTreeSet<String>| names.iter().cloned().collect::<Vec<_>>().join(", ");
    let options = groups.flat_map(|group| &group.options).map(|option| {
        let (fits, lacks) = (list(&option.fits), list(&option.lacks));
        let on = if option.on { "x" } else { "-" };
        format!("{on} {} +[{fits}] -[{lacks}]", option.name)
    });
    options.collect()
}
fn file(source: &str) -> String {
    format!("<files><file source=\"{source}\" destination=\"\"/></files>")
}

#[test]
fn a_plugin_shows_which_mods_its_option_is_for() {
    let mut world = World::new();
    let any = plugin(0, &[]);
    world.add("Campfire - Camping", &[("Campfire.esm", &any)]);
    world.add("Moss SE", &[("Moss.esp", &any), ("Bark.esp", &any)]);
    world.add("Resting", &[("Rest.esp", &any)]);
    world.add("Menus", &[("Menus.esp", &any)]);
    // An older version of the same mod, and one that everything here belongs to.
    world.add("Pines", &[("Pines.esp", &any), ("Old.esp", &any)]);
    world.plugins(Some(vec![off("Rest.esp")])).unwrap();

    let masters: [(&str, &[&str]); 11] = [
        ("Pines.esp", &["Skyrim.esm", "Menus.esp"]),
        ("Camp.esp", &["Skyrim.esm", "campfire.ESM", "Pines.esp"]),
        (
            "Two.esp",
            &["Moss.esp", "Bark.esp", "Campfire.esm", "Flag.esp"],
        ),
        ("Gone.esp", &["Gone.esm", "Campfire.esm"]),
        ("Rest patch.esp", &["Rest.esp"]),
        ("Menu patch.esp", &["Menus.esp", "Pines.esp"]),
        ("Old patch.esp", &["Old.esp"]),
        ("folder/Data/Moss patch.esp", &["Moss.esp"]),
        ("deep/meshes/Deep.esp", &["Moss.esp"]),
        ("Flag.esp", &["Moss.esp"]),
        ("Both.esp", &["Moss.esp"]),
    ];
    let contents = masters.map(|(name, masters)| (name, plugin(0, masters)));
    let folder =
        |name: &str| format!("<files><folder source=\"{name}\" destination=\"\"/></files>");
    let flags = |flags: &[&str]| {
        let flags = flags
            .iter()
            .map(|f| format!("<flag name=\"{f}\">On</flag>"));
        format!(
            "<conditionFlags>{}</conditionFlags>",
            flags.collect::<String>()
        )
    };
    let options = [
        option("Fire", "Optional", &file("Camp.esp")),
        option("Fire and more", "Optional", &file("Two.esp")),
        option("Gone", "Optional", &file("Gone.esp")),
        option("Rest", "Optional", &file("Rest patch.esp")),
        option("Menu", "Optional", &file("Menu patch.esp")),
        option("Old", "Optional", &file("Old patch.esp")),
        option("Damaged", "Optional", &file("Damaged.esp")),
        option("Folder", "Optional", &folder("folder")),
        option("Deep", "Optional", &folder("deep")),
        option("Flag", "Optional", &flags(&["flag"])),
        option("Both", "Optional", &flags(&["one", "two"])),
    ];
    let pattern = |flags: &[&str], name: &str| {
        let flags = flags
            .iter()
            .map(|f| format!("<flagDependency flag=\"{f}\" value=\"On\"/>"));
        let flags: String = flags.collect();
        format!(
            "<pattern><dependencies>{flags}</dependencies>{}</pattern>",
            file(name)
        )
    };
    let steps = pages(&[page("Patches", "", &group("Any", &options.concat()))]);
    let required = "<requiredInstallFiles><file source=\"Pines.esp\"/></requiredInstallFiles>";
    let text = steps.replace("<installSteps", &format!("{required}<installSteps"));
    let extra = pattern(&["flag"], "Flag.esp") + &pattern(&["one", "two"], "Both.esp");
    let text = text.replace(
        "</config>",
        &format!("<conditionalFileInstalls><patterns>{extra}</patterns></conditionalFileInstalls></config>"),
    );
    let mut files = vec![
        (CONFIG, text.as_bytes()),
        ("Damaged.esp", b"TES4".as_slice()),
    ];
    files.extend(
        contents
            .iter()
            .map(|(name, bytes)| (*name, bytes.as_slice())),
    );
    let zip = world.zip("Pines", &files);

    let target = world.target();
    let installer = world.store.installer(&zip, Some(&target)).unwrap().unwrap();
    let expected = [
        "x Fire +[Campfire - Camping] -[]",
        "x Fire and more +[Campfire - Camping, Moss SE] -[]",
        "- Gone +[Campfire - Camping] -[Gone.esm]",
        // This one is off in the profile.
        "- Rest +[] -[]",
        // The mod needs it anyway, so it says nothing about this option.
        "- Menu +[] -[]",
        "- Old +[] -[]",
        "- Damaged +[] -[]",
        "x Folder +[Moss SE] -[]",
        "- Deep +[] -[]",
        "x Flag +[Moss SE] -[]",
        "- Both +[] -[]",
    ];
    assert_eq!(advice(&installer), expected);

    // The import copies what the pages showed.
    let details = World::details("Pines", "2");
    let added = world
        .store
        .import_chosen(&zip, details, &installer, &[], |_| true);
    let files = world.store.list_files(&added.unwrap().variant_id).unwrap();
    let files: Vec<_> = files.into_iter().map(|file| file.path).collect();
    let expected = [
        "Camp.esp",
        "Flag.esp",
        "Moss patch.esp",
        "Pines.esp",
        "Two.esp",
    ];
    assert_eq!(files, expected);

    // Without a profile, there is only what the mod says.
    let installer = world.store.installer(&zip, None).unwrap().unwrap();
    for advice in advice(&installer) {
        assert!(
            advice.starts_with("- ") && advice.ends_with(" +[] -[]"),
            "{advice}"
        );
    }
}

#[test]
fn what_most_options_need_does_not_tell_them_apart() {
    let mut world = World::new();
    let any = plugin(0, &[]);
    world.add("Town", &[("Town.esp", &any)]);
    world.add("Moss", &[("Moss.esp", &any)]);
    // Each option with the masters of its plugin, or without a plugin.
    let mut starts = |kind: &str, needs: &[Option<&[&str]>]| {
        let mut options = String::new();
        let mut plugins = Vec::new();
        for (at, masters) in needs.iter().enumerate() {
            let name = format!("{at}.esp");
            let files = masters.map_or(String::new(), |_| file(&name));
            options += &option(&at.to_string(), "Optional", &files);
            plugins.extend(masters.map(|masters| (name, plugin(0, masters))));
        }
        let text = pages(&[page("", "", &group(kind, &options))]);
        let mut files = vec![(CONFIG, text.as_bytes())];
        files.extend(
            plugins
                .iter()
                .map(|(name, bytes)| (name.as_str(), bytes.as_slice())),
        );
        let zip = world.zip("Pines", &files);
        let target = world.target();
        let installer = world.store.installer(&zip, Some(&target)).unwrap().unwrap();
        advice(&installer)
    };
    let (town, moss, gone) = (["Town.esp"], ["Moss.esp"], ["Gone.esp"]);
    let (town, moss, gone) = (Some(&town[..]), Some(&moss[..]), Some(&gone[..]));
    let (both, none) = (["Town.esp", "Moss.esp"], ["Town.esp", "Gone.esp"]);
    let (both, none) = (Some(&both[..]), Some(&none[..]));
    assert_eq!(starts("Any", &[town]), ["x 0 +[Town] -[]"]);
    assert_eq!(
        starts("Any", &[both, none, town]),
        ["x 0 +[Moss] -[]", "- 1 +[] -[Gone.esp]", "- 2 +[] -[]"]
    );
    assert_eq!(
        starts("Any", &[town, moss, moss, Some(&[])]),
        [
            "x 0 +[Town] -[]",
            "x 1 +[Moss] -[]",
            "x 2 +[Moss] -[]",
            "- 3 +[] -[]"
        ]
    );
    // Options without a plugin do not count.
    assert_eq!(
        starts("Any", &[town, town, None, None, None])[..2],
        ["- 0 +[] -[]", "- 1 +[] -[]"]
    );
    // The one for more mods goes first.
    assert_eq!(
        starts("ExactlyOne", &[town, both, gone, gone, None])[..2],
        ["- 0 +[Town] -[]", "x 1 +[Moss, Town] -[]"]
    );
}

#[test]
fn an_installer_that_asks_for_a_mod_gives_the_reason() {
    let mut world = World::new();
    let any = plugin(0, &[]);
    let files: [(&str, &[u8]); 2] = [("Moss.esp", &any), ("SKSE/Moss.dll", b"")];
    world.add("Moss and Bark", &files);
    world.add("Resting", &[("Rest.esp", &any)]);
    world.plugins(Some(vec![off("Rest.esp")])).unwrap();
    let asks = |state: &str, files: &[&str]| {
        let files = files
            .iter()
            .map(|f| format!("<fileDependency file=\"{f}\" state=\"{state}\"/>"));
        files.collect::<String>()
    };
    let when = |name: &str, usual: &str, patterns: &[(&str, String, &str)]| {
        let patterns = patterns.iter().map(|(operator, asks, kind)| {
            format!("<pattern><dependencies operator=\"{operator}\">{asks}</dependencies><type name=\"{kind}\"/></pattern>")
        });
        let kinds = format!(
            "<dependencyType><defaultType name=\"{usual}\"/><patterns>{}</patterns></dependencyType>",
            patterns.collect::<String>()
        );
        option(name, "", "").replace("<type name=\"\"/>", &kinds)
    };
    let flag = "<flagDependency flag=\"a\" value=\"b\"/>".to_owned();
    let moss = || asks("Active", &["Moss.esp"]);
    let gone = || asks("Active", &["Gone.esp"]);
    let both = || asks("Active", &["Moss.esp", "Gone.esp"]);
    let options = [
        when("there", "Optional", &[("And", moss(), "Recommended")]),
        when("gone", "Optional", &[("And", gone(), "Recommended")]),
        when(
            "off",
            "NotUsable",
            &[("And", asks("Active", &["Rest.esp"]), "Optional")],
        ),
        when("both", "Optional", &[("And", both(), "Recommended")]),
        when("either", "Optional", &[("Or", both(), "Recommended")]),
        when(
            "several",
            "Optional",
            &[("And", gone(), "Required"), ("And", moss(), "Recommended")],
        ),
        when(
            "file",
            "NotUsable",
            &[("And", asks("Active", &["SKSE\\Moss.dll"]), "Optional")],
        ),
        when(
            "game",
            "Optional",
            &[("And", asks("Active", &["Skyrim.esm"]), "Recommended")],
        ),
        // These are about not having it, or change nothing for the better.
        when(
            "without",
            "Optional",
            &[("And", asks("Missing", &["Moss.esp"]), "Recommended")],
        ),
        when("worse", "Optional", &[("And", moss(), "NotUsable")]),
        when("anyway", "Recommended", &[("And", gone(), "Required")]),
        when(
            "flag",
            "Optional",
            &[("And", flag, "Recommended"), ("And", gone(), "Recommended")],
        ),
    ];
    let text = pages(&[page("", "", &group("Any", &options.concat()))]);
    let zip = world.zip("Pines", &[(CONFIG, text.as_bytes())]);
    let target = world.target();
    let installer = world.store.installer(&zip, Some(&target)).unwrap().unwrap();
    let expected = [
        "x there +[Moss and Bark] -[]",
        "- gone +[] -[Gone.esp]",
        "- off +[] -[Rest.esp]",
        "- both +[] -[Gone.esp]",
        "x either +[Moss and Bark] -[]",
        "x several +[Moss and Bark] -[]",
        "- file +[Moss and Bark] -[]",
        "x game +[] -[]",
        "- without +[] -[]",
        "- worse +[] -[]",
        "x anyway +[] -[]",
        "- flag +[] -[Gone.esp]",
    ];
    assert_eq!(advice(&installer), expected);
}

#[test]
fn an_option_can_name_a_mod() {
    let names = |name: &str, text: &str| !Names::new([name].into_iter()).find(text).is_empty();
    for (name, text) in [
        ("Campfire - Complete Camping System", "Campfire addon"),
        ("Immersive Armors v8.1 SE", "Patch for Immersive Armors"),
        ("SkyUI_5_2_SE", "SkyUI-SE v6.8用"),
        ("SkyTEST - Realistic Animals", "Skytest"),
        ("Rustic Soulgems", "Sorted rustic soul gems"),
        ("(2K) Rustic Soulgems", "Rustic Soulgems"),
        ("JK's Skyrim", "JKs Skyrim"),
        ("JKs Skyrim", "JK’s Skyrim Cutting Room Floor Patch"),
        ("Unofficial Skyrim Special Edition Patch 4.3.2", "USSEP v4"),
        (
            "Unofficial Skyrim Special Edition Patch",
            "Unofficial Skyrim Special Edition Patch",
        ),
        ("Static Mesh Improvement Mod - SMIM", "SMIM"),
        (
            "Caliente's Beautiful Bodies Enhancer -CBBE-",
            "CBBE Bodyslide",
        ),
        ("Audio Overhaul for Skyrim (AOS)", "AOS compatible"),
        ("Interesting NPCs SE (3DNPC)", "3DNPC"),
        ("iNeed", "iNeed"),
        ("Lux", "Lux version"),
        ("Föhren", "FÖHREN"),
    ] {
        assert!(names(name, text), "{name}: {text}");
    }
    for (name, text) in [
        ("Experience", "On - full experience (recommended)"),
        ("Main File", "Main files"),
        ("2K Textures", "2K Textures"),
        ("Skyrim 2020", "Skyrim SE 1.5.97"),
        ("MCM Helper", "MCM"),
        ("ELFX Shadows", "ELFX"),
        ("Cutting Room Floor - SSE", "SSE"),
        ("Lux", "lux"),
        ("OAR", "Oar blades"),
        ("Moss (Green)", "Green"),
        ("Moss (MS)", "MS"),
        ("Realistic Armor in Dungeons", "Raid"),
        ("Campfire", "Camp fires"),
        ("Moss", "Mossy stones"),
        ("", ""),
        ("---", "---"),
    ] {
        assert!(!names(name, text), "{name}: {text}");
    }
}

#[test]
fn a_name_is_only_a_hint() {
    let mut world = World::new();
    for name in ["Campfire SE", "Moss", "Pine Trees - More of them"] {
        world.add(name, &[(&format!("{name}.dds"), b"")]);
    }
    let plain = |names: &[&str]| -> String {
        names
            .iter()
            .map(|name| option(name, "Optional", ""))
            .collect()
    };
    let groups = [
        group(
            "ExactlyOne",
            &plain(&["Vanilla", "Don't use Campfire", "Campfire", "Moss"]),
        ),
        group("ExactlyOne", &plain(&["Moss 1.0", "Moss 2.0"])),
        group("ExactlyOne", &plain(&["Moss 1.0", "Moss 2.0", "Bark"])),
        group("ExactlyOne", &plain(&["Moss"])),
        group("Any", &plain(&["Campfire", "Campfire and Moss"])),
        group("Any", &plain(&["Pine Trees"])),
    ];
    let text = pages(&[page("", "", &groups.concat())]);
    let text = text.replace("Pines</moduleName>", "Pine Trees Patches</moduleName>");
    let zip = world.zip("Pines", &[(CONFIG, text.as_bytes())]);
    let target = world.target();
    let installer = world.store.installer(&zip, Some(&target)).unwrap().unwrap();
    let expected = [
        "- Vanilla +[] -[]",
        "- Don't use Campfire +[] -[]",
        "x Campfire +[Campfire SE] -[]",
        "- Moss +[Moss] -[]",
        // All of them name it, so that does not help to choose.
        "x Moss 1.0 +[] -[]",
        "- Moss 2.0 +[] -[]",
        "x Moss 1.0 +[Moss] -[]",
        "- Moss 2.0 +[Moss] -[]",
        "- Bark +[] -[]",
        "x Moss +[Moss] -[]",
        "- Campfire +[Campfire SE] -[]",
        "- Campfire and Moss +[Campfire SE, Moss] -[]",
        // The whole mod is about this one.
        "- Pine Trees +[] -[]",
    ];
    assert_eq!(advice(&installer), expected);
}

#[test]
fn too_much_to_look_through_gives_no_advice() {
    let mut world = World::new();
    world.add("Moss", &[("Moss.esp", &plugin(0, &[]))]);
    let patch = plugin(0, &["Moss.esp"]);
    let names: Vec<_> = (0..2_000).map(|n| format!("a/{n}")).collect();
    let mut start = |options: usize| {
        let folder = "<files><folder source=\"a\" destination=\"\"/></files>";
        let many = option("Many", "Optional", folder).repeat(options);
        let options = option("Moss patch", "Optional", &file("Patch.esp")) + &many;
        let text = pages(&[page("", "", &group("Any", &options))]);
        let mut files = vec![(CONFIG, text.as_bytes()), ("Patch.esp", patch.as_slice())];
        files.extend(names.iter().map(|name| (name.as_str(), b"".as_slice())));
        let zip = world.zip("Pines", &files);
        let target = world.target();
        let installer = world.store.installer(&zip, Some(&target)).unwrap().unwrap();
        advice(&installer).swap_remove(0)
    };
    assert_eq!(start(99), "x Moss patch +[Moss] -[]");
    // Its name still counts.
    assert_eq!(start(100), "- Moss patch +[Moss] -[]");

    // A plugin can also have a very long first record.
    let mut start = |bytes: u32| {
        let field = [&b"XXXX\x04\0"[..], &bytes.to_le_bytes(), b"ONAM\0\0"].concat();
        let length = (field.len() as u32 + bytes).to_le_bytes();
        let long = [
            b"TES4",
            &length[..],
            &[0; 16],
            &field,
            &vec![0; bytes as usize],
        ]
        .concat();
        let options = option("Moss patch", "Optional", &file("Patch.esp"))
            + &option("Long", "Optional", &file("Long.esp"))
            + &option("Long, too", "Optional", &file("Long 2.esp"));
        let text = pages(&[page("", "", &group("Any", &options))]);
        let files = [
            (CONFIG, text.as_bytes()),
            ("Patch.esp", patch.as_slice()),
            ("Long.esp", long.as_slice()),
            ("Long 2.esp", long.as_slice()),
        ];
        let zip = world.zip("Pines", &files);
        let target = world.target();
        let installer = world.store.installer(&zip, Some(&target)).unwrap().unwrap();
        advice(&installer).swap_remove(0)
    };
    assert_eq!(start(7 << 20), "x Moss patch +[Moss] -[]");
    assert_eq!(start(9 << 20), "- Moss patch +[Moss] -[]");
}
