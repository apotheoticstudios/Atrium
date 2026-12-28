//! Reads `ModuleConfig.xml` into the parts that the rules work with. Real files differ from the
//! official format in small ways, so only what the rules cannot do without makes one unreadable.
use super::{
    suggest::Advice,
    xml::{self, Node},
    GroupKind, OptionKind,
};
use crate::plugins;
use std::collections::BTreeSet;

#[derive(Debug)]
pub(super) struct Config {
    pub name: String,
    pub image: Option<String>,
    /// What the mod as a whole asks for.
    pub needs: Condition,
    pub required: Vec<Item>,
    pub steps: Vec<Step>,
    /// Files that depend on all choices together.
    pub extra: Vec<(Condition, Vec<Item>)>,
    /// The files that the conditions ask about.
    pub asks: BTreeSet<String>,
}

#[derive(Debug)]
pub(super) struct Step {
    pub name: String,
    pub visible: Condition,
    pub groups: Vec<Group>,
}

#[derive(Debug)]
pub(super) struct Group {
    pub name: String,
    pub kind: GroupKind,
    pub options: Vec<Choosable>,
}

#[derive(Debug)]
pub(super) struct Choosable {
    pub name: String,
    pub description: String,
    pub image: Option<String>,
    pub flags: Vec<(String, String)>,
    pub files: Vec<Item>,
    /// The first condition that holds decides what kind of option this is.
    pub kinds: Vec<(Condition, OptionKind)>,
    /// What the profile says about it.
    pub advice: Advice,
}

/// A file or folder to copy. Which of the two it is depends on what the ZIP has there.
#[derive(Debug)]
pub(super) struct Item {
    pub source: String,
    /// A folder's contents go into this folder. A file goes to this path, or into this folder if
    /// it keeps its name.
    pub to: String,
    pub keeps_name: bool,
    pub priority: i64,
    /// Its place in the document. Of two items with the same priority, the later one counts.
    pub at: usize,
    /// Copy it even if its option is off, always or as long as the option is usable.
    pub always: bool,
    pub if_usable: bool,
}

#[derive(Debug)]
pub(super) enum Condition {
    All(Vec<Condition>),
    /// Holds if it lists nothing, too.
    Any(Vec<Condition>),
    /// The choices so far have set this flag to this value. One that nobody set is empty.
    Flag(String, String),
    /// This file is on, off or, for None, not there.
    File(String, Option<bool>),
    /// Skyrim has this version or a newer one.
    Game([u32; 4]),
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

/// UTF-16 and UTF-8 with or without a mark at the start, or else Windows-1252. What a file says
/// about its own encoding is often wrong.
pub(super) fn decode(bytes: &[u8]) -> String {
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

pub(super) fn read(text: &str) -> Option<Config> {
    let root = xml::parse(text).filter(|root| root.name == "config")?;
    let mut reader = Reader::default();
    let needs = reader.condition(root.first("moduleDependencies"));
    let required = reader.items(root.first("requiredInstallFiles"));
    let mut steps = root.all("installSteps/installStep");
    // Older installers have their options on a single page, without any steps.
    if steps.is_empty() && root.first("optionalFileGroups").is_some() {
        steps.push(&root);
    }
    let steps: Option<_> = steps.into_iter().map(|node| reader.step(node)).collect();
    let extra = root.all("conditionalFileInstalls/patterns/pattern");
    Some(Config {
        name: root.first("moduleName").map_or("", Node::text).to_owned(),
        image: image(root.first("moduleImage")),
        needs,
        required,
        steps: sort(steps?, root.first("installSteps"), |step: &Step| &step.name),
        extra: extra
            .into_iter()
            .map(|node| {
                let condition = reader.condition(node.first("dependencies"));
                (condition, reader.items(node.first("files")))
            })
            .collect(),
        asks: reader.asks,
    })
}

#[derive(Default)]
struct Reader {
    items: usize,
    asks: BTreeSet<String>,
}

impl Reader {
    fn step(&mut self, node: &Node<'_>) -> Option<Step> {
        let groups = node.all("optionalFileGroups/group");
        let groups: Option<_> = groups.into_iter().map(|node| self.group(node)).collect();
        let list = node.first("optionalFileGroups");
        Some(Step {
            name: name(node),
            visible: self.condition(node.first("visible")),
            groups: sort(groups?, list, |group: &Group| &group.name),
        })
    }

    fn group(&mut self, node: &Node<'_>) -> Option<Group> {
        let kinds = [
            ("SelectAtLeastOne", GroupKind::AtLeastOne),
            ("SelectAtMostOne", GroupKind::AtMostOne),
            ("SelectExactlyOne", GroupKind::ExactlyOne),
            ("SelectAll", GroupKind::All),
            ("SelectAny", GroupKind::Any),
        ];
        let options = node.all("plugins/plugin").into_iter();
        let options = options.map(|node| self.option(node)).collect();
        Some(Group {
            name: name(node),
            kind: known(&kinds, node.get("type")?)?,
            options: sort(options, node.first("plugins"), |option: &Choosable| {
                &option.name
            }),
        })
    }

    fn option(&mut self, node: &Node<'_>) -> Choosable {
        let by_condition = node.all("typeDescriptor/dependencyType/patterns/pattern");
        let mut kinds: Vec<_> = by_condition
            .into_iter()
            .map(|node| {
                let condition = self.condition(node.first("dependencies"));
                (condition, option_kind(node.first("type")))
            })
            .collect();
        let usual = node.first("typeDescriptor/type");
        let usual = usual.or_else(|| node.first("typeDescriptor/dependencyType/defaultType"));
        kinds.push((Condition::All(Vec::new()), option_kind(usual)));
        let flags = node.all("conditionFlags/flag").into_iter();
        Choosable {
            name: name(node),
            description: node.first("description").map_or("", Node::text).to_owned(),
            image: image(node.first("image")),
            flags: flags
                .map(|flag| (name(flag), flag.text().to_owned()))
                .collect(),
            files: self.items(node.first("files")),
            kinds,
            advice: Advice::default(),
        }
    }

    fn items(&mut self, node: Option<&Node<'_>>) -> Vec<Item> {
        let nodes = node.into_iter().flat_map(|node| &node.children);
        nodes
            .filter(|node| matches!(node.name, "file" | "folder"))
            .filter_map(|node| {
                let from = node.get("source")?;
                let into = node.get("destination").unwrap_or(from);
                let (source, to) = (tidy(from), tidy(into));
                let yes = |name| {
                    node.get(name)
                        .is_some_and(|value| value == "1" || value.eq_ignore_ascii_case("true"))
                };
                self.items += 1;
                Some(Item {
                    keeps_name: to.is_empty() || into.ends_with(['/', '\\']),
                    source,
                    to,
                    priority: node
                        .get("priority")
                        .and_then(|value| value.parse().ok())
                        .unwrap_or(0),
                    at: self.items,
                    always: yes("alwaysInstall"),
                    if_usable: yes("installIfUsable"),
                })
            })
            // One without a source has nothing to copy.
            .filter(|item| !item.source.is_empty())
            .collect()
    }

    fn condition(&mut self, node: Option<&Node<'_>>) -> Condition {
        let Some(node) = node else {
            return Condition::All(Vec::new());
        };
        let text = |node: &Node<'_>, name| node.get(name).unwrap_or_default().to_owned();
        let parts = node.children.iter().map(|child| match child.name {
            "dependencies" => self.condition(Some(child)),
            "flagDependency" => Condition::Flag(text(child, "flag"), text(child, "value")),
            "gameDependency" => Condition::Game(version(&text(child, "version"))),
            "fileDependency" => {
                let wanted = match text(child, "state").to_ascii_lowercase().as_str() {
                    "missing" => None,
                    "inactive" => Some(false),
                    _ => Some(true),
                };
                let file = tidy(&text(child, "file"));
                self.asks.insert(file.clone());
                Condition::File(file, wanted)
            }
            // Versions of script extenders and of old mod managers. Atrium cannot tell them.
            _ => Condition::All(Vec::new()),
        });
        let parts = parts.collect();
        match node.get("operator") {
            Some(operator) if operator.eq_ignore_ascii_case("or") => Condition::Any(parts),
            _ => Condition::All(parts),
        }
    }
}

/// The first four numbers. Whatever is not a number counts as zero.
pub(super) fn version(text: &str) -> [u32; 4] {
    let mut numbers = text.split('.').map(|part| part.trim().parse().unwrap_or(0));
    std::array::from_fn(|_| numbers.next().unwrap_or(0))
}

fn name(node: &Node<'_>) -> String {
    node.get("name").unwrap_or_default().to_owned()
}

fn image(node: Option<&Node<'_>>) -> Option<String> {
    let path = node?.get("path")?;
    (!path.is_empty()).then(|| tidy(path))
}

fn option_kind(node: Option<&Node<'_>>) -> OptionKind {
    let kinds = [
        ("Required", OptionKind::Required),
        ("Recommended", OptionKind::Recommended),
        ("CouldBeUsable", OptionKind::CouldBeUsable),
        ("NotUsable", OptionKind::NotUsable),
    ];
    let kind = node.and_then(|node| known(&kinds, node.get("name")?));
    kind.unwrap_or(OptionKind::Optional)
}

/// Some authors write these names in lower case.
fn known<T: Copy>(kinds: &[(&str, T)], name: &str) -> Option<T> {
    let mut kinds = kinds.iter();
    let found = kinds.find(|(known, _)| known.eq_ignore_ascii_case(name));
    found.map(|(_, kind)| *kind)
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

/// A path with single forward slashes, and none at its ends.
fn tidy(path: &str) -> String {
    let parts = path.split(['/', '\\']);
    let parts: Vec<_> = parts.filter(|part| !matches!(*part, "" | ".")).collect();
    parts.join("/")
}
