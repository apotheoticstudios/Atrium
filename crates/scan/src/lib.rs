//! What is in the game folder, what changed there between two looks, and what Steam put there.
//!
//! Nothing here opens a file of the game, follows a link or writes anything. Where only the contents
//! of a file can give the answer, the caller is told which files to read.
mod changes;
mod list;
mod steam;
mod text;

pub use changes::{changes, Change, Changes, Differs, Kind};
pub use list::{list, Entry, Gap, Listing, Numbers};
pub use steam::{compare, originals, Compared, Found, Original};
pub use text::{lines, settings, Line, Setting};

use std::borrow::Cow;

/// What went wrong and what to do now, in words for the player. Looks like the one of atrium-storage.
#[derive(Clone, Debug, PartialEq)]
pub struct Failure {
    pub code: &'static str,
    pub message: Cow<'static, str>,
}
impl Failure {
    const fn new(code: &'static str, message: &'static str) -> Self {
        let message = Cow::Borrowed(message);
        Self { code, message }
    }
}
type Result<T> = std::result::Result<T, Failure>;

/// A path or name for comparing. Windows does not care about the case of letters, but keeps apart
/// what else looks alike, such as wide letters and ligatures.
fn key(path: &str) -> String {
    if path.is_ascii() {
        return path.to_ascii_uppercase();
    }
    path.chars().map(upper).collect()
}

/// Windows maps single characters. Skips mappings that do not reverse, such as dotless i to I,
/// because treating two names as different is the safe answer.
fn upper(c: char) -> char {
    let mut mapped = c.to_uppercase();
    match (mapped.next(), mapped.next()) {
        (Some(up), None) if up.to_lowercase().eq([c]) => up,
        _ => c,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_case_of_letters_makes_no_difference() {
        for (a, b) in [
            ("Data/Stone.DDS", "data/stone.dds"),
            ("\u{C9}t\u{E9}", "\u{E9}T\u{C9}"),
            ("\u{41C}\u{418}\u{420}", "\u{43C}\u{438}\u{440}"),
        ] {
            assert_eq!(key(a), key(b), "{a} {b}");
        }
        for (a, b) in [
            ("a", "\u{FF41}"),
            ("strasse", "stra\u{DF}e"),
            ("i", "\u{131}"),
            ("k", "\u{212A}"),
            ("\u{E9}", "e\u{301}"),
        ] {
            assert_ne!(key(a), key(b), "{a} {b}");
        }
    }
}
