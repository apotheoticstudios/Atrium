//! Just enough XML for the file of an installer: elements, attributes and text. A document cannot
//! define entities of its own, and nothing outside of it is ever read.
use std::borrow::Cow;

/// Real installers stay below 20.
const DEEPEST: usize = 64;

#[derive(Debug, Default, PartialEq)]
pub(super) struct Node<'a> {
    /// Without the prefix of a namespace.
    pub name: &'a str,
    attributes: Vec<(&'a str, Cow<'a, str>)>,
    pub children: Vec<Node<'a>>,
    text: String,
}

impl<'a> Node<'a> {
    pub fn get(&self, attribute: &str) -> Option<&str> {
        let mut found = self
            .attributes
            .iter()
            .filter(|(name, _)| *name == attribute);
        found.next().map(|(_, value)| value.trim())
    }

    pub fn text(&self) -> &str {
        self.text.trim()
    }

    /// The name as it should be. The first versions of the installer format misspell their own.
    pub fn tag(&self) -> Cow<'a, str> {
        match self.name.contains("dancy") || self.name.contains("dancies") {
            true => self.name.replace("danc", "denc").into(),
            false => self.name.into(),
        }
    }

    /// Every node at a path of names below this one, such as `patterns/pattern`.
    pub fn all(&self, path: &str) -> Vec<&Self> {
        path.split('/').fold(vec![self], |nodes, name| {
            let children = nodes.into_iter().flat_map(|node| &node.children);
            children.filter(|child| child.tag() == name).collect()
        })
    }

    pub fn first(&self, path: &str) -> Option<&Self> {
        self.all(path).into_iter().next()
    }
}

/// None if this is not well-formed. This does not recurse, and the depth has a limit because
/// everything that walks through the nodes does.
pub(super) fn parse(text: &str) -> Option<Node<'_>> {
    // The outermost one stands for the document around the root element.
    let mut open = vec![Node::default()];
    let mut rest = text;
    while !rest.is_empty() {
        let Some(tag) = rest.strip_prefix('<') else {
            let (plain, after) = rest.split_at(rest.find('<').unwrap_or(rest.len()));
            open.last_mut()?.text += &unescape(plain);
            rest = after;
            continue;
        };
        rest = if let Some(comment) = tag.strip_prefix("!--") {
            comment.split_once("-->")?.1
        } else if let Some(data) = tag.strip_prefix("![CDATA[") {
            let (plain, after) = data.split_once("]]>")?;
            open.last_mut()?.text += plain;
            after
        } else if let Some(instruction) = tag.strip_prefix('?') {
            instruction.split_once("?>")?.1
        } else if tag.starts_with('!') {
            document_type(tag)?
        } else if let Some(end) = tag.strip_prefix('/') {
            let (name, after) = end.split_once('>')?;
            let node = open.pop()?;
            if node.name != local(name.trim_end()) {
                return None;
            }
            open.last_mut()?.children.push(node);
            after
        } else {
            let (node, closed, after) = start(tag)?;
            if closed {
                open.last_mut()?.children.push(node);
            } else if open.len() > DEEPEST {
                return None;
            } else {
                open.push(node);
            }
            after
        };
    }
    let mut document = open.pop().filter(|_| open.is_empty())?;
    let root = document.children.pop()?;
    document.children.is_empty().then_some(root)
}

/// Reads an opening tag behind its `<`. Also returns whether it closes itself, and what follows.
fn start(tag: &str) -> Option<(Node<'_>, bool, &str)> {
    let end = tag.find(|c: char| c.is_ascii_whitespace() || matches!(c, '/' | '>'))?;
    let (name, mut rest) = tag.split_at(end);
    let mut node = Node {
        name: is_name(name).then(|| local(name))?,
        ..Node::default()
    };
    loop {
        rest = rest.trim_start();
        if let Some(after) = rest.strip_prefix('>') {
            return Some((node, false, after));
        }
        if let Some(after) = rest.strip_prefix("/>") {
            return Some((node, true, after));
        }
        let (name, value) = rest.split_once('=')?;
        let value = value.trim_start();
        let quote = value.chars().next().filter(|c| matches!(c, '"' | '\''))?;
        let (value, after) = value[1..].split_once(quote)?;
        let name = Some(name.trim_end()).filter(|name| is_name(name))?;
        node.attributes.push((name, unescape(value)));
        rest = after;
    }
}

fn is_name(name: &str) -> bool {
    let odd = |c: char| c.is_whitespace() || "<>&\"'/=".contains(c);
    !name.is_empty() && !name.contains(odd)
}

fn local(name: &str) -> &str {
    name.rsplit_once(':').map_or(name, |(_, local)| local)
}

/// Skips `!DOCTYPE …>`, which can hold declarations in brackets.
fn document_type(tag: &str) -> Option<&str> {
    let mut depth = 0;
    let end = tag.find(|c| {
        match c {
            '[' => depth += 1,
            ']' => depth -= 1,
            _ => (),
        }
        c == '>' && depth == 0
    })?;
    Some(&tag[end + 1..])
}

fn unescape(text: &str) -> Cow<'_, str> {
    let mut parts = text.split('&');
    let plain = parts.next().unwrap_or_default();
    if plain.len() == text.len() {
        return text.into();
    }
    let mut full = plain.to_owned();
    for part in parts {
        let known = part.split_once(';');
        match known.and_then(|(name, after)| Some((entity(name)?, after))) {
            Some((c, after)) => {
                full.push(c);
                full += after;
            }
            // Not an entity after all, so it stays the way it was written.
            None => {
                full.push('&');
                full += part;
            }
        }
    }
    full.into()
}

fn entity(name: &str) -> Option<char> {
    match name {
        "lt" => Some('<'),
        "gt" => Some('>'),
        "amp" => Some('&'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        _ => {
            let number = name.strip_prefix('#')?;
            let code = match number.strip_prefix(['x', 'X']) {
                Some(hex) => u32::from_str_radix(hex, 16),
                None => number.parse(),
            };
            char::from_u32(code.ok()?)
        }
    }
}
