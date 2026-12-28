//! The links with which nexusmods.com hands a download to a mod manager.
use crate::{Failure, Result};
use atrium_storage::nexus::GAME;
use url::Url;

/// What the website adds to a link after a click, so that a free account may download the file.
/// It has no `Debug`, since it is as good as a key for a while.
#[derive(Clone, PartialEq)]
pub struct Pass {
    pub(crate) key: String,
    pub(crate) expires: u64,
}
pub enum Link {
    File {
        mod_id: u32,
        file_id: u32,
        pass: Option<Pass>,
    },
    /// Without a number it is the newest revision.
    Collection { slug: String, revision: Option<u32> },
}

/// Reads `nxm://skyrimspecialedition/mods/<id>/files/<id>?key=...&expires=...&user_id=...`,
/// `nxm://skyrimspecialedition/collections/<name>/revisions/<number>`, and the address of a
/// collection on the website, which can lead to one of its tabs.
pub fn parse_link(text: &str) -> Result<Link> {
    const UNKNOWN: Failure = Failure::new(
        "UNKNOWN_LINK",
        "Atrium does not know this kind of link. Use “Mod manager download” on the page of a file, or the address of a collection.",
    );
    let text = text.trim();
    let url = Url::parse(text)
        .or_else(|_| Url::parse(&format!("https://{text}")))
        .map_err(|_| UNKNOWN)?;
    let host = url.host_str().ok_or(UNKNOWN)?;
    let mut path = url.path_segments().ok_or(UNKNOWN)?.peekable();
    let website = match url.scheme() {
        "nxm" => false,
        "http" | "https" if host == "nexusmods.com" || host.ends_with(".nexusmods.com") => true,
        _ => return Err(UNKNOWN),
    };
    let game = if website {
        path.next_if_eq(&"games");
        path.next().ok_or(UNKNOWN)?
    } else {
        host
    };
    let path: Vec<&str> = path.collect();
    let id = |text: &str| text.parse().ok().filter(|&id: &u32| id > 0);
    // Links for the account rather than a game look like nxm://oauth/callback or nxm://premium.
    let link = match path[..] {
        ["mods", mod_id, "files", file_id] if !website => {
            id(mod_id)
                .zip(id(file_id))
                .map(|(mod_id, file_id)| Link::File {
                    mod_id,
                    file_id,
                    pass: pass(&url),
                })
        }
        ["collections", slug, ref rest @ ..] => {
            let revision = match rest {
                [] | ["revisions", "latest"] => Some(None),
                ["revisions", number] => id(number).map(Some),
                ["revisions", number, ..] if website => id(number).map(Some),
                _ => None,
            };
            let plain = |c: char| c.is_ascii_alphanumeric() || c == '_';
            let fine = (1..=64).contains(&slug.len()) && slug.chars().all(plain);
            revision.filter(|_| fine).map(|revision| Link::Collection {
                slug: slug.to_owned(),
                revision,
            })
        }
        _ => None,
    };
    let link = link.ok_or(UNKNOWN)?;
    // The website uses the first of these names, and Mod Organizer the second.
    if ![GAME, "SkyrimSE"]
        .iter()
        .any(|name| name.eq_ignore_ascii_case(game))
    {
        return Err(Failure::new(
            "WRONG_GAME",
            "This link is for another game. Atrium only downloads files for Skyrim Special Edition.",
        ));
    }
    Ok(link)
}

fn pass(url: &Url) -> Option<Pass> {
    let value = |wanted: &str| {
        let mut pairs = url.query_pairs();
        pairs
            .find(|(name, _)| name == wanted)
            .map(|(_, value)| value.into_owned())
    };
    let key = value("key").filter(|key| !key.is_empty() && key.len() <= 256);
    let expires = value("expires").and_then(|expires| expires.parse().ok());
    key.zip(expires).map(|(key, expires)| Pass { key, expires })
}

/// Whether nxm links open in this copy of Atrium. Nothing where that is not possible.
pub fn handles_links() -> Option<bool> {
    #[cfg(windows)]
    return Some(crate::handler::is_on());
    #[cfg(not(windows))]
    None
}

/// Makes nxm links open in Atrium for the current user, or gives them back to the program that
/// had them before.
pub fn set_handles_links(on: bool) -> Result<()> {
    #[cfg(windows)]
    return crate::handler::set(on);
    #[cfg(not(windows))]
    {
        let _ = on;
        Err(Failure::new(
            "NOT_WINDOWS",
            "Atrium can only take over download links on Windows.",
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn code(text: &str) -> &'static str {
        parse_link(text)
            .err()
            .map_or("fine", |failure| failure.code)
    }

    #[test]
    fn every_kind_of_link() {
        const LINK: &str =
            "nxm://skyrimspecialedition/mods/48213/files/900123?key=a%2Bb-_&expires=1700000000&user_id=5";
        let file = |text: &str| match parse_link(text) {
            Ok(Link::File {
                mod_id,
                file_id,
                pass,
            }) => (mod_id, file_id, pass),
            _ => panic!("{text}"),
        };
        let (mod_id, file_id, pass) = file(LINK);
        let pass = pass.unwrap();
        assert_eq!((mod_id, file_id), (48213, 900_123));
        assert_eq!((pass.key.as_str(), pass.expires), ("a+b-_", 1_700_000_000));
        assert!(file("NXM://SkyrimSE/mods/1/files/2").2.is_none());
        for (text, expected) in [
            ("nxm://fallout4/mods/1/files/2", "WRONG_GAME"),
            ("nxm://fallout4/collections/abc/revisions/1", "WRONG_GAME"),
            ("nxm://skyrimspecialedition/mods/1", "UNKNOWN_LINK"),
            ("nxm://skyrimspecialedition/mods/1/files/0", "UNKNOWN_LINK"),
            (
                "nxm://skyrimspecialedition/mods/1/files/99999999999",
                "UNKNOWN_LINK",
            ),
            (
                "nxm://skyrimspecialedition/mods/1/files/2/more",
                "UNKNOWN_LINK",
            ),
            ("nxm://oauth/callback?code=1&state=2", "UNKNOWN_LINK"),
            ("nxm://premium", "UNKNOWN_LINK"),
            ("nxm:skyrimspecialedition", "UNKNOWN_LINK"),
            (
                "https://www.nexusmods.com/skyrimspecialedition/mods/1/files/2",
                "UNKNOWN_LINK",
            ),
            ("", "UNKNOWN_LINK"),
        ] {
            assert_eq!(code(text), expected, "{text}");
        }
        never_panics(LINK);
    }

    #[test]
    fn links_to_collections() {
        const LINK: &str =
            "https://www.nexusmods.com/games/skyrimspecialedition/collections/ab3_X/revisions/12/mods?tab=1#top";
        let find = |text: &str| match parse_link(text) {
            Ok(Link::Collection { slug, revision }) => Some((slug, revision)),
            _ => None,
        };
        for (text, revision) in [
            (LINK, Some(12)),
            (
                "nxm://skyrimspecialedition/collections/ab3_X/revisions/12",
                Some(12),
            ),
            ("nxm://SkyrimSE/collections/ab3_X/revisions/latest", None),
            (
                "next.nexusmods.com/skyrimspecialedition/collections/ab3_X/revisions/3",
                Some(3),
            ),
            (
                "https://nexusmods.com/skyrimspecialedition/collections/ab3_X",
                None,
            ),
        ] {
            assert_eq!(find(text), Some(("ab3_X".into(), revision)), "{text}");
        }
        for (address, expected) in [
            (
                "nexusmods.com/games/fallout4/collections/abc/revisions/1",
                "WRONG_GAME",
            ),
            (
                "evilnexusmods.com/skyrimspecialedition/collections/abc",
                "UNKNOWN_LINK",
            ),
            (
                "nexusmods.com/skyrimspecialedition/collections",
                "UNKNOWN_LINK",
            ),
            ("nexusmods.com", "UNKNOWN_LINK"),
            (
                "ftp://nexusmods.com/skyrimspecialedition/collections/abc",
                "UNKNOWN_LINK",
            ),
        ] {
            assert_eq!(code(address), expected, "{address}");
        }
        let long = "a".repeat(65);
        for rest in [
            "",
            "/",
            "a%2Fb",
            "%2e%2e",
            "a-b",
            "\u{e9}t\u{e9}",
            &long,
            "abc/revisions",
            "abc/revisions/",
            "abc/revisions/0",
            "abc/revisions/-1",
            "abc/revisions/4294967296",
            "abc/revisions/1/mods",
            "abc/files/1",
        ] {
            let link = format!("nxm://skyrimspecialedition/collections/{rest}");
            assert_eq!(code(&link), "UNKNOWN_LINK", "{link}");
        }
        never_panics(LINK);
    }

    fn never_panics(link: &str) {
        for at in 0..link.len() {
            code(&link[..at]);
            for byte in [0, b'%', b'/', b'?', b':', b'@', b'[', b' ', 0xff] {
                let mut bytes = link.as_bytes().to_vec();
                bytes[at] = byte;
                code(&String::from_utf8_lossy(&bytes));
            }
        }
    }
}
