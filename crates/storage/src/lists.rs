//! The mod list of a profile as text, for a forum, a spreadsheet or another program. It has no
//! notes, folders or files of the user in it.
use crate::{check, organize, read_rows, Result, Store, Target};
use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};
use std::fmt::Write as _;

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Format {
    Csv,
    Json,
    Markdown,
}
impl Format {
    /// The name that a new file starts with.
    pub fn file(self) -> &'static str {
        match self {
            Self::Csv => "Mod list.csv",
            Self::Json => "Mod list.json",
            Self::Markdown => "Mod list.md",
        }
    }
}

#[derive(Serialize)]
struct Listed {
    enabled: bool,
    name: String,
    version: String,
    category: String,
    author: String,
    section: Option<String>,
    link: Option<String>,
}

/// A cell of a spreadsheet, which must not take a name for a formula.
fn cell(text: &str) -> String {
    let formula = text.starts_with(['=', '+', '-', '@', '\t', '\r']);
    let guard = if formula { "'" } else { "" };
    format!("\"{guard}{}\"", text.replace('"', "\"\""))
}
/// Names can have signs that Markdown would read.
fn plain(text: &str) -> String {
    let mut safe = String::new();
    for c in text.chars() {
        if "\\`*_[]<>|#~&".contains(c) {
            safe.push('\\');
        }
        safe.push(c);
    }
    safe
}

impl Store {
    pub fn mod_list_as(&self, target: &Target, format: Format) -> Result<String> {
        check(&self.0, target)?;
        let sections = organize::read(&self.0, &target.id)?;
        let mut section = None;
        let mut find = self.0.prepare(
            "SELECT v.mod_id,v.name,v.version,v.category,v.author,n.mod_id FROM variants v
             LEFT JOIN nexus_files n ON n.variant_id=v.id WHERE v.id=?1",
        )?;
        let mut mods = Vec::new();
        for row in read_rows(&self.0, &target.id)? {
            let found = find.query_row([&row.variant_id], |r| {
                let id: String = r.get(0)?;
                // The last heading in front of a mod is the one that it is under.
                let above = sections
                    .iter()
                    .rev()
                    .find(|s| s.before.as_ref() == Some(&id));
                if let Some(above) = above {
                    section = Some(above.name.clone());
                }
                let page: Option<u32> = r.get(5)?;
                Ok(Listed {
                    enabled: row.enabled,
                    name: r.get(1)?,
                    version: r.get(2)?,
                    category: r.get(3)?,
                    author: r.get(4)?,
                    section: section.clone(),
                    link: page.map(|id| {
                        format!("https://www.nexusmods.com/skyrimspecialedition/mods/{id}")
                    }),
                })
            });
            mods.extend(found.optional()?);
        }
        Ok(match format {
            Format::Json => serde_json::to_string_pretty(&mods).map_err(std::io::Error::other)?,
            Format::Csv => {
                // Excel only reads other alphabets with this mark in front.
                let mut text = String::from("\u{feff}");
                text +=
                    "\"On\",\"Name\",\"Version\",\"Category\",\"Author\",\"Section\",\"Link\"\r\n";
                for listed in &mods {
                    let on = if listed.enabled { "yes" } else { "no" };
                    let cells = [
                        on,
                        &listed.name,
                        &listed.version,
                        &listed.category,
                        &listed.author,
                        listed.section.as_deref().unwrap_or_default(),
                        listed.link.as_deref().unwrap_or_default(),
                    ];
                    text += &cells.map(cell).join(",");
                    text += "\r\n";
                }
                text
            }
            Format::Markdown => {
                let mut text = String::new();
                let mut last = &None;
                for (listed, at) in mods.iter().zip(1..) {
                    if listed.section != *last {
                        last = &listed.section;
                        let name = plain(last.as_deref().unwrap_or_default());
                        let _ = write!(text, "\n## {name}\n\n");
                    }
                    let name = plain(&listed.name);
                    let name = match &listed.link {
                        Some(link) => format!("[{name}]({link})"),
                        None => name,
                    };
                    let off = if listed.enabled { "" } else { " (disabled)" };
                    let _ = writeln!(text, "{at}. {name} {}{off}", plain(&listed.version));
                }
                text.trim_start().to_owned()
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{organize::Section, plugins::tests::World, Action};

    #[test]
    fn a_list_fits_a_spreadsheet_a_forum_and_a_program() {
        let mut world = World::new();
        let oak = world.add("Oak", &[("a.dds", b"1")]);
        // Windows allows no such name for the archive.
        let rename = "UPDATE variants SET name='=Oak \"1\"' WHERE id=?1";
        world.store.0.execute(rename, [&oak]).unwrap();
        world.add("Ash_[SE]", &[("b.dds", b"1")]);
        world.rows[1].enabled = false;
        world.save();
        world
            .store
            .set_nexus_source(&oak, Some((5, Some(6))))
            .unwrap();
        let view = world.store.execute(Action::Load).unwrap();
        let ash = view.variants.iter().find(|v| v.name == "Ash_[SE]").unwrap();
        let section = Section {
            name: "Trees".into(),
            mark: String::new(),
            closed: false,
            before: Some(ash.mod_id.clone()),
        };
        let target = world.target();
        world.store.set_sections(&target, &[section]).unwrap();
        let list = |format| world.store.mod_list_as(&target, format).unwrap();
        let link = "https://www.nexusmods.com/skyrimspecialedition/mods/5";
        assert_eq!(
            list(Format::Csv),
            format!(
                "\u{feff}\"On\",\"Name\",\"Version\",\"Category\",\"Author\",\"Section\",\"Link\"\r\n\
                 \"yes\",\"'=Oak \"\"1\"\"\",\"1\",\"Other\",\"Unknown\",\"\",\"{link}\"\r\n\
                 \"no\",\"Ash_[SE]\",\"1\",\"Other\",\"Unknown\",\"Trees\",\"\"\r\n"
            )
        );
        assert_eq!(
            list(Format::Markdown),
            format!("1. [=Oak \"1\"]({link}) 1\n\n## Trees\n\n2. Ash\\_\\[SE\\] 1 (disabled)\n")
        );
        let json: serde_json::Value = serde_json::from_str(&list(Format::Json)).unwrap();
        assert_eq!(json[0]["link"], link);
        assert_eq!(json[1]["section"], "Trees");
    }
}
