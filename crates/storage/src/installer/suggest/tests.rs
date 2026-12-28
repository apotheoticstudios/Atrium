use super::*;
use crate::{
    installer::{choose::settle, config::Rule, Membership},
    plugins::tests::{off, plugin, World},
};
use std::path::Path;
use Rule::*;

const CONFIG: &str = "fomod/ModuleConfig.xml";

fn config(inside: &str) -> String {
    format!("<?xml version=\"1.0\"?>\n<config><moduleName>Pines</moduleName>{inside}</config>")
}

fn pages(pages: &[String]) -> String {
    let pages = pages.concat();
    config(&format!(
        "<installSteps order=\"Explicit\">{pages}</installSteps>"
    ))
}

fn page(name: &str, visible: &str, groups: &str) -> String {
    format!(
        "<installStep name=\"{name}\"><visible>{visible}</visible>
        <optionalFileGroups order=\"Explicit\">{groups}</optionalFileGroups></installStep>"
    )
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

/// The start of a group whose options are, by letter: Required, recommended, optional, could be
/// usable and not usable. In the result, an option is on (x) or off (-). A capital X and = stand
/// for the same in an option that is locked.
fn states(rule: Rule, kinds: &str, fits: &[Fit], choice: Option<&[usize]>) -> String {
    let kind = |letter| match letter {
        'R' => Kind::Required,
        'r' => Kind::Recommended,
        'o' => Kind::Optional,
        'c' => Kind::CouldBeUsable,
        'n' => Kind::NotUsable,
        other => panic!("{other}"),
    };
    let kinds: Vec<_> = kinds.chars().map(kind).collect();
    let decided = rule == Rule::All || (rule.is_single() && kinds.contains(&Kind::Required));
    let locked = |kind: &Kind| decided || matches!(kind, Kind::Required | Kind::NotUsable);
    let on = settle(rule, &kinds, fits, choice);
    let states = on
        .iter()
        .zip(&kinds)
        .map(|(on, kind)| match (on, locked(kind)) {
            (true, true) => 'X',
            (false, true) => '=',
            (true, false) => 'x',
            (false, false) => '-',
        });
    states.collect()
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
        let start = states(group, kinds, &fits, None);
        assert_eq!(start, expected, "{group:?} {kinds} {fits:?}");
        // It never changes what someone chose.
        for choice in [&[][..], &[0], &[1], &[0, 2]] {
            let usual = states(group, kinds, &[Unknown; 3], Some(choice));
            if !choice.iter().any(|&at| &kinds[at..=at] == "n") {
                assert_eq!(states(group, kinds, &fits, Some(choice)), usual);
            }
        }
    }
}

/// What each option says about the profile, and whether it is on.
fn advice(world: &World, zip: &Path, profile: Option<&str>) -> Vec<String> {
    let package = Package::open(zip, |_| true).unwrap();
    let plan = world.store.plan(&package, profile, &[]).unwrap();
    let groups = plan.steps.iter().flat_map(|step| &step.groups);
    let list = |names: &BTreeSet<String>| names.iter().cloned().collect::<Vec<_>>().join(", ");
    let options = groups.flat_map(|group| &group.options).map(|option| {
        let (fits, lacks) = (list(&option.fits), list(&option.lacks));
        let on = if option.selected { "x" } else { "-" };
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
    assert_eq!(advice(&world, &zip, Some("default")), expected);

    // The import copies what the pages showed.
    let details = World::details("Pines", "2");
    let package = Package::open(&zip, |_| true).unwrap();
    let choices = world
        .store
        .plan(&package, Some("default"), &[])
        .unwrap()
        .choices;
    let added = world
        .store
        .import_package(&package, details, &choices, Some("default"), |_| true);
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

    // A collection says itself what to choose.
    let mut package = package;
    package.member = Some(Membership {
        collection: "none".into(),
        plugins: Vec::new(),
    });
    let plan = world.store.plan(&package, None, &[]).unwrap();
    let mut options = plan.steps[0].groups[0].options.iter();
    assert!(options.all(|option| !option.selected && option.fits.is_empty()));
}

#[test]
fn what_most_options_need_does_not_tell_them_apart() {
    let mut world = World::new();
    let any = plugin(0, &[]);
    world.add("Town", &[("Town.esp", &any)]);
    world.add("Moss", &[("Moss.esp", &any)]);
    // Each option with the masters of its plugin, or without a plugin.
    let starts = |kind: &str, needs: &[Option<&[&str]>]| {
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
        advice(&world, &zip, Some("default"))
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
    assert_eq!(advice(&world, &zip, Some("default")), expected);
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
    assert_eq!(advice(&world, &zip, Some("default")), expected);
}

#[test]
fn too_much_to_look_through_gives_no_advice() {
    let mut world = World::new();
    world.add("Moss", &[("Moss.esp", &plugin(0, &[]))]);
    let patch = plugin(0, &["Moss.esp"]);
    let names: Vec<_> = (0..2_000).map(|n| format!("a/{n}")).collect();
    let start = |options: usize| {
        let folder = "<files><folder source=\"a\" destination=\"\"/></files>";
        let many = option("Many", "Optional", folder).repeat(options);
        let options = option("Moss patch", "Optional", &file("Patch.esp")) + &many;
        let text = pages(&[page("", "", &group("Any", &options))]);
        let mut files = vec![(CONFIG, text.as_bytes()), ("Patch.esp", patch.as_slice())];
        files.extend(names.iter().map(|name| (name.as_str(), b"".as_slice())));
        let zip = world.zip("Pines", &files);
        advice(&world, &zip, Some("default")).swap_remove(0)
    };
    assert_eq!(start(499), "x Moss patch +[Moss] -[]");
    // Its name still counts.
    assert_eq!(start(500), "- Moss patch +[Moss] -[]");

    // A plugin can also have a very long first record.
    let start = |bytes: u32| {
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
        advice(&world, &zip, Some("default")).swap_remove(0)
    };
    assert_eq!(start(7 << 20), "x Moss patch +[Moss] -[]");
    assert_eq!(start(9 << 20), "- Moss patch +[Moss] -[]");
}
