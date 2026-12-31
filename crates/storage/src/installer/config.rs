//! What an installer says. A FOMOD keeps it in fomod/ModuleConfig.xml. The other kinds of
//! archives become the same thing, so that one evaluation and one page do for all.
//!
//! Real files differ from the official format in small ways, so only what the rules cannot do
//! without makes one unreadable.
use super::{
    choose::{Kind, State},
    xml::{self, Node},
    Files,
};
use crate::{path_key::fold, plugins, preview::data_path, unpack::without_ends};
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct Config {
    pub name: Option<String>,
    pub image: Option<String>,
    /// What the mod as a whole asks for.
    pub needs: Condition,
    pub required: Vec<Item>,
    pub steps: Vec<Step>,
    /// Files that depend on what was chosen in all steps.
    pub conditional: Vec<(Condition, Vec<Item>)>,
    /// The files that conditions ask for, with key and name.
    pub asked: BTreeMap<String, String>,
}
#[derive(Default)]
pub(super) struct Step {
    pub name: String,
    pub visible: Condition,
    pub groups: Vec<Group>,
}
pub(super) struct Group {
    pub name: String,
    pub rule: Rule,
    pub options: Vec<Choosable>,
}
pub(super) struct Choosable {
    pub name: String,
    pub description: String,
    pub image: Option<String>,
    pub kind: Kind,
    /// The first condition that is met decides the kind.
    pub kinds: Vec<(Condition, Kind)>,
    pub files: Vec<Item>,
    pub flags: Vec<(String, String)>,
}
impl Config {
    /// The paths of all pictures.
    pub fn images(&self) -> impl Iterator<Item = &str> {
        let groups = self.steps.iter().flat_map(|step| &step.groups);
        let options = groups.flat_map(|group| &group.options);
        let images = options.filter_map(|option| option.image.as_deref());
        self.image.as_deref().into_iter().chain(images)
    }
}
/// How many options of a group can be chosen.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Rule {
    Any,
    All,
    ExactlyOne,
    AtMostOne,
    AtLeastOne,
}
impl Rule {
    pub(super) fn is_single(self) -> bool {
        matches!(self, Self::ExactlyOne | Self::AtMostOne)
    }
}

/// A file or folder to install. Which of the two it is depends on what the archive has there.
#[derive(Default)]
pub(super) struct Item {
    /// As written, to tell the user.
    pub name: String,
    /// The key of the path in the archive.
    pub source: String,
    /// The path below Data. A file can also go into this folder under its own name.
    pub dest: String,
    pub keeps_name: bool,
    pub priority: i64,
    /// Its place in the document. Of two items with the same priority, the later one counts.
    pub at: usize,
    /// Installed even if the option is not chosen, or if it at least could be.
    pub always: bool,
    pub if_usable: bool,
}

pub(super) enum Condition {
    All(Vec<Condition>),
    /// Never holds if it lists nothing.
    Any(Vec<Condition>),
    /// The name as written, and the key. No file has an empty key, which stands for a name that
    /// no file can have.
    File(String, String, State),
    /// The choices so far have set this flag to this value. One that nobody set is empty.
    Flag(String, String),
    /// Skyrim has this version or a newer one.
    Game([u32; 4]),
    ScriptExtender,
}
impl Condition {
    /// All flags that it asks about, with their values.
    pub fn flags(&self) -> Vec<(&str, &str)> {
        match self {
            Self::All(parts) | Self::Any(parts) => parts.iter().flat_map(Self::flags).collect(),
            Self::Flag(name, value) => vec![(name, value)],
            _ => Vec::new(),
        }
    }
}
impl Default for Condition {
    fn default() -> Self {
        Self::All(Vec::new())
    }
}

/// What fomod/info.xml says about the mod.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
pub struct Info {
    pub name: Option<String>,
    pub version: Option<String>,
    pub author: Option<String>,
    pub website: Option<String>,
    pub description: Option<String>,
}

pub(super) fn info(bytes: &[u8]) -> Info {
    let mut info = Info::default();
    let text = decode(bytes);
    for node in xml::parse(&text).iter().flat_map(|root| &root.children) {
        // The page offers these for its fields, which take this many characters.
        let (field, longest) = match node.name.to_ascii_lowercase().as_str() {
            "name" => (&mut info.name, 64),
            "version" => (&mut info.version, 40),
            "author" => (&mut info.author, 80),
            "website" => (&mut info.website, 2000),
            "description" => (&mut info.description, 20_000),
            _ => continue,
        };
        let lines = longest == 20_000;
        let value = node.text().replace("\r\n", "\n");
        let value = value.replace(|c: char| c.is_control() && !(lines && c == '\n'), " ");
        let value: String = value.trim().chars().take(longest).collect();
        *field = Some(value.trim_end().to_owned()).filter(|value| !value.is_empty());
    }
    info
}

/// UTF-16 and UTF-8 with or without a mark at the start, or else Windows-1252. What a file says
/// about its own encoding is often wrong.
// shortcut: other old code pages than Windows-1252 show wrong letters, use a detector if that
// turns out to be common
fn decode(bytes: &[u8]) -> String {
    let wide = |unit: fn([u8; 2]) -> u16| {
        let units = bytes.chunks_exact(2).map(|pair| unit([pair[0], pair[1]]));
        char::decode_utf16(units)
            .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
            .collect()
    };
    match bytes {
        [0xFF, 0xFE, ..] | [b'<', 0, ..] => wide(u16::from_le_bytes),
        [0xFE, 0xFF, ..] | [0, b'<', ..] => wide(u16::from_be_bytes),
        _ => plugins::decode(bytes),
    }
}

/// None if this is damaged, or no installer at all.
pub(super) fn read(bytes: &[u8], files: &Files) -> Option<Config> {
    let text = decode(bytes);
    let root = xml::parse(&text).filter(|root| root.name == "config")?;
    let mut reader = Reader {
        files,
        items: 0,
        asked: BTreeMap::new(),
    };
    let needs = reader.condition(root.first("moduleDependencies"));
    let required = reader.items(root.first("requiredInstallFiles"));
    let mut steps = root.all("installSteps/installStep");
    // Older installers have their options on a single page, without any steps.
    if steps.is_empty() && root.first("optionalFileGroups").is_some() {
        steps.push(&root);
    }
    let steps = steps.into_iter().map(|node| reader.step(node)).collect();
    let steps = sort(steps, root.first("installSteps"), |step: &Step| &step.name);
    let conditional = root.all("conditionalFileInstalls/patterns/pattern");
    let conditional = conditional.into_iter().map(|node| {
        let condition = reader.condition(node.first("dependencies"));
        (condition, reader.items(node.first("files")))
    });
    let conditional: Vec<_> = conditional.collect();
    let empty = required.is_empty() && steps.is_empty() && conditional.is_empty();
    (!empty).then(|| Config {
        name: root.first("moduleName").map(|node| node.text().to_owned()),
        image: reader.image(root.first("moduleImage")),
        needs,
        required,
        steps,
        conditional,
        asked: reader.asked,
    })
}

struct Reader<'a> {
    files: &'a Files,
    items: usize,
    asked: BTreeMap<String, String>,
}
impl Reader<'_> {
    fn step(&mut self, node: &Node<'_>) -> Step {
        let groups = node.all("optionalFileGroups/group").into_iter();
        let groups = groups.map(|node| self.group(node)).collect();
        let list = node.first("optionalFileGroups");
        Step {
            name: name(node),
            visible: self.condition(node.first("visible")),
            groups: sort(groups, list, |group: &Group| &group.name),
        }
    }

    fn group(&mut self, node: &Node<'_>) -> Group {
        let rules = [
            ("SelectAtLeastOne", Rule::AtLeastOne),
            ("SelectAtMostOne", Rule::AtMostOne),
            ("SelectExactlyOne", Rule::ExactlyOne),
            ("SelectAll", Rule::All),
        ];
        let options = node.all("plugins/plugin").into_iter();
        let options = options.map(|node| self.option(node)).collect();
        Group {
            name: name(node),
            rule: known(&rules, node.get("type")).unwrap_or(Rule::Any),
            options: sort(options, node.first("plugins"), |option: &Choosable| {
                &option.name
            }),
        }
    }

    fn option(&mut self, node: &Node<'_>) -> Choosable {
        let kinds = node.all("typeDescriptor/dependencyType/patterns/pattern");
        let kinds = kinds.into_iter().map(|node| {
            let condition = self.condition(node.first("dependencies"));
            (condition, kind(node.first("type")))
        });
        let kinds = kinds.collect();
        let usual = node.first("typeDescriptor/type");
        let usual = usual.or_else(|| node.first("typeDescriptor/dependencyType/defaultType"));
        let flags = node.all("conditionFlags/flag").into_iter();
        Choosable {
            name: name(node),
            description: node.first("description").map_or("", Node::text).to_owned(),
            image: self.image(node.first("image")),
            kind: kind(usual),
            kinds,
            files: self.items(node.first("files")),
            flags: flags
                .map(|flag| (name(flag), flag.text().to_owned()))
                .collect(),
        }
    }

    fn items(&mut self, node: Option<&Node<'_>>) -> Vec<Item> {
        let nodes = node.into_iter().flat_map(|node| &node.children);
        let nodes = nodes.filter(|node| matches!(node.name, "file" | "folder"));
        let items = nodes.filter_map(|node| {
            let name = node.get("source")?;
            let into = node.get("destination").unwrap_or(name);
            // As the names in the archive.
            let source = fold(&without_ends(&tidy(name)));
            let yes = |name| {
                let value = node.get(name).unwrap_or_default();
                value == "1" || value.eq_ignore_ascii_case("true")
            };
            self.items += 1;
            // Authors write an empty name for an option that installs nothing.
            (!source.is_empty()).then(|| Item {
                name: name.to_owned(),
                source,
                dest: Some(tidy(into))
                    .filter(|into| !into.eq_ignore_ascii_case("data"))
                    .unwrap_or_default(),
                keeps_name: into.ends_with(['/', '\\']),
                priority: node
                    .get("priority")
                    .and_then(|value| value.parse().ok())
                    .unwrap_or(0),
                at: self.items,
                always: yes("alwaysInstall"),
                if_usable: yes("installIfUsable"),
            })
        });
        items.collect()
    }

    fn condition(&mut self, node: Option<&Node<'_>>) -> Condition {
        let Some(node) = node else {
            return Condition::default();
        };
        let text = |node: &Node<'_>, name| node.get(name).unwrap_or_default().to_owned();
        let parts = node.children.iter().map(|child| match &*child.tag() {
            "dependencies" => self.condition(Some(child)),
            "flagDependency" => Condition::Flag(text(child, "flag"), text(child, "value")),
            "gameDependency" | "falloutDependency" => {
                Condition::Game(version(&text(child, "version")))
            }
            // The first versions of the format have the shorter name.
            "fileDependency" | "dependency" => {
                let state = match text(child, "state").to_ascii_lowercase().as_str() {
                    "missing" => State::Missing,
                    "inactive" => State::Inactive,
                    _ => State::Active,
                };
                let name = text(child, "file");
                let key = data_path(&tidy(&name)).map_or(String::new(), |(name, key)| {
                    self.asked.insert(key.clone(), name);
                    key
                });
                Condition::File(name, key, state)
            }
            // shortcut: any version of SKSE will do, compare them if an installer asks
            "skseDependency" | "foseDependency" => Condition::ScriptExtender,
            // Versions of old mod managers, and of script extenders for other games.
            _ => Condition::default(),
        });
        let parts = parts.collect();
        match node.get("operator") {
            Some(operator) if operator.eq_ignore_ascii_case("or") => Condition::Any(parts),
            _ => Condition::All(parts),
        }
    }

    /// The path of a picture in the archive, if it is there.
    fn image(&self, node: Option<&Node<'_>>) -> Option<String> {
        let key = fold(&tidy(node?.get("path")?));
        let place = self.files.file(&key)?;
        Some(self.files.list[place].path.clone())
    }
}

/// The first four numbers of a version. Whatever is not a number counts as zero.
pub(super) fn version(text: &str) -> [u32; 4] {
    let mut numbers = text.split('.').map(|part| part.trim().parse().unwrap_or(0));
    std::array::from_fn(|_| numbers.next().unwrap_or(0))
}

fn name(node: &Node<'_>) -> String {
    node.get("name").unwrap_or_default().to_owned()
}

fn kind(node: Option<&Node<'_>>) -> Kind {
    let kinds = [
        ("Required", Kind::Required),
        ("Recommended", Kind::Recommended),
        ("CouldBeUsable", Kind::CouldBeUsable),
        ("NotUsable", Kind::NotUsable),
    ];
    known(&kinds, node.and_then(|node| node.get("name"))).unwrap_or(Kind::Optional)
}

/// Some authors write these names in lower case.
fn known<T: Copy>(all: &[(&str, T)], name: Option<&str>) -> Option<T> {
    let mut all = all.iter();
    let found = all.find(|(known, _)| name.is_some_and(|name| known.eq_ignore_ascii_case(name)));
    found.map(|(_, one)| *one)
}

/// Lists are sorted by name unless they say something else.
fn sort<T>(mut list: Vec<T>, node: Option<&Node<'_>>, name: fn(&T) -> &String) -> Vec<T> {
    match node.and_then(|node| node.get("order")) {
        None | Some("Ascending") => list.sort_by(|a, b| name(a).cmp(name(b))),
        Some("Descending") => list.sort_by(|a, b| name(b).cmp(name(a))),
        // Explicit
        _ => (),
    }
    list
}

/// A path the way archives write it. Leaves anything unsafe to later checks.
fn tidy(path: &str) -> String {
    let parts = path.split(['/', '\\']).map(str::trim);
    let parts: Vec<_> = parts.filter(|part| !matches!(*part, "" | ".")).collect();
    parts.join("/")
}
