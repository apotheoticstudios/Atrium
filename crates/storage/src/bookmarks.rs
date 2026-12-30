use crate::{Failure, Result};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use url::Url;

#[derive(Debug, PartialEq, Serialize)]
pub struct Bookmark {
    id: String,
    title: String,
    url: String,
}

pub(crate) fn parse_address(raw: &str) -> Result<String> {
    let raw = raw.trim();
    let invalid = || {
        Failure::new(
            "INVALID_URL",
            "Use a complete HTTP or HTTPS address without embedded credentials.",
        )
    };
    if raw.len() > 4096 || raw.contains(['\\', '"']) || raw.chars().any(char::is_control) {
        return Err(invalid());
    }
    let url = Url::parse(raw).map_err(|_| invalid())?;
    if !matches!(url.scheme(), "http" | "https")
        || !url.has_host()
        || !url.username().is_empty()
        || url.password().is_some()
        || !raw
            .to_ascii_lowercase()
            .starts_with(&format!("{}://", url.scheme()))
    {
        return Err(invalid());
    }
    Ok(url.to_string())
}

pub(crate) fn save(db: &Connection, title: String, url: String) -> Result<()> {
    let title = title.trim();
    if title.is_empty() || title.chars().count() > 120 || title.chars().any(char::is_control) {
        return Err(Failure::new(
            "INVALID_TITLE",
            "Enter a bookmark name with 1 to 120 characters.",
        ));
    }
    let address = parse_address(&url)?;
    let added = db.execute(
        "INSERT INTO bookmarks(id,title,url) VALUES(lower(hex(randomblob(16))),?1,?2)
         ON CONFLICT(url) DO NOTHING",
        params![title, address],
    )?;
    if added == 0 {
        return Err(Failure::new(
            "DUPLICATE_LINK",
            "This link is already bookmarked.",
        ));
    }
    Ok(())
}
pub(crate) fn list(db: &Connection) -> Result<Vec<Bookmark>> {
    let mut stmt = db.prepare("SELECT id,title,url FROM bookmarks ORDER BY rowid DESC")?;
    let rows = stmt.query_map([], |r| {
        Ok(Bookmark {
            id: r.get(0)?,
            title: r.get(1)?,
            url: r.get(2)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

impl crate::Store {
    /// Notes the page of a site that a version came from.
    pub fn set_page(&mut self, variant: &str, address: &str) -> Result<()> {
        let address = parse_address(address)?;
        self.0.execute(
            "INSERT OR REPLACE INTO pages(variant_id,address) SELECT id,?2 FROM variants WHERE id=?1",
            params![variant, address],
        )?;
        Ok(())
    }
    pub fn bookmark_url(&self, id: &str) -> Result<String> {
        let url: String = self
            .0
            .query_row("SELECT url FROM bookmarks WHERE id=?1", [id], |r| r.get(0))
            .optional()?
            .ok_or_else(|| {
                Failure::new("MISSING_LINK", "This link was removed. Reload the library.")
            })?;
        parse_address(&url)
    }
}
