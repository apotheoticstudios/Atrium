//! Turns bytes into short lines, and reads the time and the level in front of them.
#[cfg(test)]
mod tests;

use serde::Serialize;
use std::{borrow::Cow, fmt};

/// Bytes that are read of a line.
pub(crate) const LONGEST_LINE: usize = 8 << 10;
/// Characters that are kept of a value.
const LONGEST: usize = 2000;
/// Bytes of a file that is read in one piece. Crash reports seldom have more than 300 KB.
const LARGEST: usize = 8 << 20;

/// What the bytes 0x80 to 0x9F mean in Windows-1252.
const WINDOWS_1252: [char; 32] = [
    '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8D}', 'Ž', '\u{8F}',
    '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9D}', 'ž', 'Ÿ',
];

/// Defines patterns that are compiled once, when they are first used.
macro_rules! patterns {
    ($($name:ident = $pattern:expr;)*) => {
        $(static $name: std::sync::LazyLock<regex::Regex> =
            std::sync::LazyLock::new(|| regex::Regex::new($pattern).expect("a valid pattern"));)*
    };
}
pub(crate) use patterns;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Level {
    #[default]
    Info,
    Warning,
    Error,
}
impl Level {
    /// The names of spdlog, which most SKSE plugins use, and those of the modding tools.
    pub(crate) fn named(word: &str) -> Option<Self> {
        Some(match word.to_ascii_lowercase().as_str() {
            "trace" | "debug" | "info" | "message" | "t" | "d" | "i" => Self::Info,
            "warning" | "warn" | "w" => Self::Warning,
            "error" | "err" | "critical" | "fatal" | "fatalerror" | "e" | "c" => Self::Error,
            _ => return None,
        })
    }
}

/// The start of a file, as UTF-8 if it was UTF-16.
pub(crate) fn plain(bytes: &[u8]) -> Cow<'_, [u8]> {
    match &bytes[..bytes.len().min(LARGEST)] {
        [0xFF, 0xFE, wide @ ..] => {
            let units = wide
                .chunks_exact(2)
                .map(|b| u16::from_le_bytes([b[0], b[1]]));
            let text = char::decode_utf16(units).map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER));
            Cow::Owned(text.collect::<String>().into_bytes())
        }
        [0xEF, 0xBB, 0xBF, text @ ..] | text => Cow::Borrowed(text),
    }
}

/// A line without its end. Each line is decoded on its own, so that a damaged one spoils no other.
pub(crate) fn decode(line: &[u8]) -> Cow<'_, str> {
    let mut end = line.len().min(LONGEST_LINE);
    // Not in the middle of a letter.
    while end < line.len() && end > 0 && line[end] & 0xC0 == 0x80 {
        end -= 1;
    }
    let line = &line[..end];
    // UTF-16 that is read piece by piece has a zero behind every plain letter.
    let text = if line.contains(&0) {
        let line: Vec<u8> = line.iter().copied().filter(|byte| *byte != 0).collect();
        Cow::Owned(String::from_utf8(line).unwrap_or_else(|e| windows_1252(e.as_bytes())))
    } else {
        std::str::from_utf8(line).map_or_else(|_| windows_1252(line).into(), Cow::Borrowed)
    };
    match text {
        Cow::Borrowed(text) => Cow::Borrowed(text.trim_end()),
        Cow::Owned(text) => Cow::Owned(text.trim_end().to_owned()),
    }
}
fn windows_1252(bytes: &[u8]) -> String {
    let char = |&byte: &u8| match byte {
        0x80..=0x9F => WINDOWS_1252[usize::from(byte) - 0x80],
        _ => char::from(byte),
    };
    bytes.iter().map(char).collect()
}

/// A value to keep: without control characters and spaces around it, and not too long.
pub(crate) fn kept(text: &str) -> String {
    let text = text.trim().chars();
    text.map(|c| if c.is_control() { ' ' } else { c })
        .take(LONGEST)
        .collect()
}
/// The same, unless nothing is left.
pub(crate) fn some(text: &str) -> Option<String> {
    Some(kept(text)).filter(|text| !text.is_empty())
}
/// Adds to a list that must not grow without end.
pub(crate) fn add<T>(list: &mut Vec<T>, item: T, most: usize) {
    if list.len() < most {
        list.push(item);
    }
}
pub(crate) fn hex(digits: &str) -> Option<u32> {
    u32::from_str_radix(digits, 16).ok()
}
/// An error or exit code. Many programs write 0xC0000005 as -1073741819.
pub(crate) fn code(digits: &str) -> Option<u32> {
    digits.parse::<i64>().ok().map(|code| code as u32)
}

/// A time as the program wrote it: local, and often without a date.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Time {
    /// Year, month and day.
    day: Option<[u16; 3]>,
    clock: [u16; 3],
    utc: bool,
}
impl fmt::Display for Time {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        if let Some([year, month, day]) = self.day {
            write!(f, "{year:04}-{month:02}-{day:02} ")?;
        }
        let [hour, minute, second] = self.clock;
        let zone = if self.utc { "Z" } else { "" };
        write!(f, "{hour:02}:{minute:02}:{second:02}{zone}")
    }
}

patterns! {
    ZONE = r"^ ?(?:UTC)?[+-]\d\d:\d\d";
}

/// Takes the time off the start of a line:
/// - `[12/27/2026 - 03:04:05PM]` of Papyrus,
/// - `[2026-12-27 15:04:05.678]`, `[12/27/26 15:04:05]` or only `[15:04:05.678]` of SKSE plugins,
///   with or without brackets,
/// - `15:04:05:678` of ReShade and `[27-12-2026 15:04:05]` of Nemesis.
pub(crate) fn time(line: &str) -> Option<(Time, &str)> {
    let text = line.strip_prefix('[').unwrap_or(line);
    let (day, text) = date(text).map_or((None, text), |(day, rest)| (Some(day), rest));
    // Some write `15-04-05`, which only behind a date is clear.
    let signs: &[char] = if day.is_some() { &[':', '-'] } else { &[':'] };
    let (mut hour, rest) = number(text, 2)?;
    let (minute, rest) = number(rest.strip_prefix(signs)?, 2)?;
    let (second, mut rest) = number(rest.strip_prefix(signs)?, 2)?;
    if let Some(fraction) = rest.strip_prefix(['.', ',', ':']) {
        rest = fraction.trim_start_matches(|c: char| c.is_ascii_digit());
    }
    for (name, hours) in [("AM", 0), ("PM", 12)] {
        if let Some(after) = rest.strip_prefix(name) {
            rest = after;
            hour = hour % 12 + hours;
        }
    }
    let utc = rest.starts_with('Z');
    rest = rest.strip_prefix('Z').unwrap_or(rest);
    // Local time with its distance from UTC.
    rest = ZONE.find(rest).map_or(rest, |zone| &rest[zone.end()..]);
    if line.starts_with('[') {
        rest = rest.strip_prefix(']')?;
    }
    let time = Time {
        day,
        clock: [hour, minute, second],
        utc,
    };
    (hour < 24 && minute < 60 && second < 61).then_some((time, rest))
}
/// Reads `2026-12-27`, `27-12-2026`, `12/27/2026` or `12/27/26`, and what parts it from the time.
fn date(text: &str) -> Option<([u16; 3], &str)> {
    let (day, rest) = if let Some((year, rest)) = number(text, 4) {
        let (month, rest) = number(rest.strip_prefix('-')?, 2)?;
        let (day, rest) = number(rest.strip_prefix('-')?, 2)?;
        ([year, month, day], rest)
    } else {
        let (first, rest) = number(text, 2)?;
        let month_first = rest.starts_with('/');
        let (second, rest) = number(rest.strip_prefix(['/', '-'])?, 2)?;
        let rest = rest.strip_prefix(['/', '-'])?;
        let short = || number(rest, 2).map(|(year, rest)| (2000 + year, rest));
        let (year, rest) = number(rest, 4).or_else(short)?;
        let [month, day] = if month_first {
            [first, second]
        } else {
            [second, first]
        };
        ([year, month, day], rest)
    };
    let rest = rest.strip_prefix(" - ").or(rest.strip_prefix(['T', ' ']))?;
    ((1..=12).contains(&day[1]) && (1..=31).contains(&day[2])).then_some((day, rest))
}
fn number(text: &str, digits: usize) -> Option<(u16, &str)> {
    let (number, rest) = text.split_at_checked(digits)?;
    let plain = number.bytes().all(|byte| byte.is_ascii_digit());
    Some((number.parse().ok().filter(|_| plain)?, rest))
}
