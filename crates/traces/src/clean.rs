//! Takes private data out of a text that a player wants to share.
//!
//! This is the second net. A report should be made of chosen facts in the first place: a command
//! line, the name of a character or of a private mod looks like any other text here.
#[cfg(test)]
mod tests;

use crate::text::patterns;
use regex::{escape, Captures, Regex, Replacer};
use std::{cmp::Reverse, net::Ipv6Addr};

/// Shorter names are parts of too many other things.
const SHORTEST_NAME: usize = 3;

patterns! {
    // Settings with a key in them, and the tokens of Nexus Mods.
    KEY = r#"(?i)((?:api|private)[ _-]?key|(?:access|refresh|session|auth)[ _-]?token|(?:client|shared)[ _-]?secret|authorization|passwor[dt])(["']?\s*[:=]\s*)(?:"[^"]*"?|'[^']*'?|(?:bearer\s+|basic\s+)?[^\s"',;]+)"#;
    TOKEN = r"\beyJ[\w-]+\.[\w-]+\.[\w-]+";
    QUERY = r#"(?i)\b([a-z][a-z0-9+.-]*://[^\s"'<>?]*)\?[^\s"'<>]+"#;
    USERS = r#"(?i)([\\/]Users[\\/]+)[^\\/:*?"<>|\r\n\t]+"#;
    STEAM_ID = r"\b7656119\d{10}\b|\bSTEAM_\d:\d:\d+\b|\[U:\d:\d+\]";
    ACCOUNT = r"(?i)\b(userdata[\\/]+)\d+";
    E_MAIL = r"(?:[\w.%+-]|<name>)+@[\w-]+(?:\.[\w-]+)*\.[A-Za-z]{2,}\b";
    IPV4 = r"\b\d{1,3}(?:\.\d{1,3}){3}\b";
    IPV6 = r"\b[0-9A-Fa-f]{1,4}(?::[0-9A-Fa-f]{0,4}){2,7}";
    // Of local accounts and of those of a company.
    SID = r"\bS-1-(?:5-21|12-1)(?:-\d+)+";
    PATH = r"(?i)\b[a-z]:[\\/]|\\\\[\w.-]+\\|\B~[\\/]|\B/(?:users|home)/";
}

/// What only the caller knows about this computer and its user.
#[derive(Debug, Default)]
pub struct Private<'a> {
    /// Keys and tokens.
    pub secrets: &'a [&'a str],
    /// The folder of the user's account. It becomes `~`.
    pub home: Option<&'a str>,
    /// Of the user and of the computer. They become `<name>` where they are whole words.
    pub names: &'a [&'a str],
    /// Other folders and what to write instead, such as `<library>` and `<game>`.
    pub folders: &'a [(&'a str, &'a str)],
}

/// Cleans texts with the same private data.
pub struct Cleaner {
    secrets: Vec<String>,
    home: Option<Regex>,
    names: Vec<Regex>,
    folders: Vec<(Regex, String)>,
}
impl Cleaner {
    pub fn new(private: &Private) -> Self {
        // One of them can be a part of another, which must then come first.
        let mut secrets = private.secrets.to_vec();
        secrets.retain(|secret| !secret.is_empty());
        secrets.sort_by_key(|secret| Reverse(secret.len()));
        let mut names = private.names.to_vec();
        names.retain(|name| name.chars().count() >= SHORTEST_NAME);
        names.sort_by_key(|name| Reverse(name.len()));
        let mut folders = private.folders.to_vec();
        folders.sort_by_key(|(path, _)| Reverse(path.len()));

        let mut cleaner = Self {
            secrets: secrets.into_iter().map(str::to_owned).collect(),
            home: private.home.and_then(folder),
            names: names
                .into_iter()
                .map(|name| any_case(&escape(name)))
                .collect(),
            folders: Vec::new(),
        };
        // The text has these paths without names and the home folder when it is their turn.
        let folders = folders.into_iter().filter_map(|(path, shown)| {
            Some((folder(&cleaner.without_names(path))?, shown.to_owned()))
        });
        cleaner.folders = folders.collect();
        cleaner
    }

    pub fn clean(&self, text: &str) -> String {
        let mut text = self.without_names(text);
        for (folder, shown) in &self.folders {
            replace(&mut text, folder, |_: &Captures| shown.clone());
        }
        replace(&mut text, &STEAM_ID, "<steam id>");
        replace(&mut text, &ACCOUNT, "$1<steam id>");
        replace(&mut text, &E_MAIL, "<e-mail>");
        replace_if(&mut text, &IPV4, "<address>", is_address);
        replace_if(&mut text, &IPV6, "<address>", |_, found, _| {
            is_address_6(found)
        });
        replace(&mut text, &SID, "<account id>");
        text
    }

    /// The first steps: secrets, the home folder and names.
    fn without_names(&self, text: &str) -> String {
        let mut text = text.to_owned();
        for secret in &self.secrets {
            text = text.replace(secret, "<secret>");
        }
        replace(&mut text, &KEY, "$1$2<secret>");
        replace(&mut text, &TOKEN, "<secret>");
        replace(&mut text, &QUERY, "$1?<removed>");
        if let Some(home) = &self.home {
            replace(&mut text, home, "~");
        }
        replace(&mut text, &USERS, "$1<name>");
        for name in &self.names {
            // `Jane_save` has the name in it, `Janet` has not.
            replace_if(&mut text, name, "<name>", |before, _, after| {
                !before.ends_with(char::is_alphanumeric)
                    && !after.starts_with(char::is_alphanumeric)
            });
        }
        text
    }
}
/// Whether a text still names a folder of a PC, after cleaning it.
pub fn has_path(text: &str) -> bool {
    PATH.is_match(text)
}

fn replace(text: &mut String, pattern: &Regex, with: impl Replacer) {
    if let std::borrow::Cow::Owned(new) = pattern.replace_all(text, with) {
        *text = new;
    }
}
/// Replaces what is private, going by the text before, the found one and the text after.
fn replace_if(
    text: &mut String,
    pattern: &Regex,
    with: &str,
    private: impl Fn(&str, &str, &str) -> bool,
) {
    let all = std::mem::take(text);
    let mut end = 0;
    for found in pattern.find_iter(&all) {
        if private(&all[..found.start()], found.as_str(), &all[found.end()..]) {
            text.push_str(&all[end..found.start()]);
            text.push_str(with);
            end = found.end();
        }
    }
    text.push_str(&all[end..]);
}

fn any_case(pattern: &str) -> Regex {
    Regex::new(&format!("(?i){pattern}")).expect("escaped text")
}
/// Finds a folder in any case, and with `/`, `\` or the doubled `\\` of JSON files.
fn folder(path: &str) -> Option<Regex> {
    let parts = path.split(['\\', '/']).filter(|part| !part.is_empty());
    let parts: Vec<String> = parts.map(escape).collect();
    let last = path.trim_end_matches(['\\', '/']).chars().last()?;
    // Not `C:\Games2` for `C:\Games`.
    let end = if last.is_alphanumeric() { r"\b" } else { "" };
    Some(any_case(&(parts.join(r"[\\/]+") + end)))
}

/// Tells an IPv4 address from a version such as 1.5.97.0, which looks the same.
fn is_address(before: &str, found: &str, after: &str) -> bool {
    let digit = |text: &str| text.starts_with(|c: char| c.is_ascii_digit());
    let parts: Vec<u8> = found
        .split('.')
        .filter_map(|part| part.parse().ok())
        .collect();
    if parts.len() != 4 || before.ends_with('.') || after.strip_prefix('.').is_some_and(digit) {
        return false;
    }
    if before.ends_with("//") || before.ends_with('@') || after.strip_prefix(':').is_some_and(digit)
    {
        return true;
    }
    let start = before.ceil_char_boundary(before.len().saturating_sub(24));
    let before = before[start..].to_lowercase();
    let file = before.trim_end_matches([' ', '(', '\t']);
    let version = before.contains("version") || file.ends_with(".dll") || file.ends_with(".exe");
    // Versions mostly have small numbers and end with 0. The address of a computer never does.
    let small = parts[0] < 10 && parts.iter().all(|part| *part < 100);
    !(version || small || parts[3] == 0)
}
/// Only public addresses and those of a home network. `::` also stands between names in code.
fn is_address_6(found: &str) -> bool {
    // The colon at the end is a part of `2001:db8::`, but not of `fe80::1: no answer`.
    let address = found.parse::<Ipv6Addr>();
    let address = address.or_else(|_| found.trim_end_matches(':').parse());
    address.is_ok_and(|address| {
        let first = address.segments()[0];
        first >> 13 == 1 || first >> 9 == 0x7E || first >> 6 == 0x3FA
    })
}
