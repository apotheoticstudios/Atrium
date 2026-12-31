//! Reads the XML of BodySlide. Mods often have files that a strict reader refuses (a bare `&`,
//! control characters, old Windows text), and BodySlide accepts them, so this one does too.

pub struct Tag<'a> {
    pub name: &'a str,
    /// `</name>`
    pub end: bool,
    /// Where it starts in the text.
    pub at: usize,
    /// From `<` to `>`.
    pub whole: &'a str,
    attributes: &'a str,
    text: &'a str,
}

/// All tags in their order. Comments and declarations are left out.
pub fn tags(source: &str) -> impl Iterator<Item = Tag<'_>> {
    let mut rest = source;
    std::iter::from_fn(move || {
        loop {
            rest = &rest[rest.find('<')?..];
            if let Some(comment) = rest.strip_prefix("<!--") {
                rest = &comment[comment.find("-->")?..];
                continue;
            }
            let close = end_of_tag(rest)?;
            let inside = &rest[1..close];
            let (at, whole) = (source.len() - rest.len(), &rest[..=close]);
            rest = &rest[close + 1..];
            if inside.starts_with(['?', '!']) {
                continue;
            }
            let end = inside.starts_with('/');
            let inside = inside.trim_matches('/').trim();
            let (name, attributes) = inside
                .split_once(char::is_whitespace)
                .unwrap_or((inside, ""));
            let text = &rest[..rest.find('<').unwrap_or(rest.len())];
            return Some(Tag {
                name,
                end,
                at,
                whole,
                attributes,
                text,
            });
        }
    })
}

/// The `>` that ends the tag. One inside quotes does not.
fn end_of_tag(tag: &str) -> Option<usize> {
    let mut quote = None;
    tag.char_indices().find_map(|(at, c)| {
        match quote {
            Some(q) if q == c => quote = None,
            Some(_) => (),
            None if c == '"' || c == '\'' => quote = Some(c),
            None if c == '>' => return Some(at),
            None => (),
        }
        None
    })
}

impl Tag<'_> {
    /// Everything that it says, as it is in the file.
    pub fn raw(&self) -> [&str; 5] {
        [self.name, " ", self.attributes, " ", self.text]
    }

    pub fn text(&self) -> String {
        decode(self.text.trim())
    }

    pub fn attribute(&self, wanted: &str) -> Option<String> {
        let mut rest = self.attributes;
        loop {
            let (name, after) = rest.split_once('=')?;
            let after = after.trim_start();
            let quote = after.chars().next().filter(|c| matches!(c, '"' | '\''))?;
            let (value, next) = after[1..].split_once(quote)?;
            if name.trim() == wanted {
                return Some(decode(value));
            }
            rest = next;
        }
    }
}

fn decode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let entity = rest.find(';').and_then(|end| {
            let c = match &rest[1..end] {
                "amp" => '&',
                "lt" => '<',
                "gt" => '>',
                "quot" => '"',
                "apos" => '\'',
                other => {
                    let number = other.strip_prefix('#')?;
                    let code = match number.strip_prefix(['x', 'X']) {
                        Some(hex) => u32::from_str_radix(hex, 16),
                        None => number.parse(),
                    };
                    char::from_u32(code.ok()?)?
                }
            };
            Some((c, end + 1))
        });
        let (c, length) = entity.unwrap_or(('&', 1));
        out.push(c);
        rest = &rest[length..];
    }
    out + rest
}

pub fn encode(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_mods_really_contain() {
        let source = "\u{feff}<?xml version=\"1.0\"?><!-- <Group name=\"no\"> -->\
            <Group name = 'Tom & Jerry &amp; Co > 1'>\n<Member name=\"A &#65; &#x42; &quot;\"/></Group>\
            <OutputFile GenWeights=\"false\">\n  shoes &lt;1&gt; \n</OutputFile>";
        let all: Vec<_> = tags(source).collect();
        assert_eq!(all.len(), 5);
        assert_eq!(all[0].attribute("name").unwrap(), "Tom & Jerry & Co > 1");
        assert_eq!(all[1].attribute("name").unwrap(), "A A B \"");
        assert!(all[2].end && all[2].name == "Group");
        assert_eq!(all[3].attribute("GenWeights").unwrap(), "false");
        assert_eq!(all[3].text(), "shoes <1>");
        assert_eq!(all[3].attribute("Weights"), None);
    }

    #[test]
    fn a_broken_file_ends_without_a_crash() {
        for source in [
            "<",
            "<a",
            "<!--",
            "<a b=\"",
            "<a b>",
            "&",
            "<a>&#xFFFFFFFF;&;&#;",
            "<ä b='ö",
        ] {
            for tag in tags(source) {
                tag.text();
                tag.attribute("b");
            }
        }
    }

    #[test]
    fn a_name_survives_writing_and_reading() {
        let name = "Kid's \"<Tom> & Jerry\" &amp;";
        let source = format!("<Member name=\"{}\"/>", encode(name));
        assert_eq!(
            tags(&source).next().unwrap().attribute("name").unwrap(),
            name
        );
    }
}
