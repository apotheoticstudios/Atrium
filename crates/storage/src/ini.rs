//! Changes single settings in an INI file and leaves every other byte as it is.
//!
//! Windows reads the first of several equal keys, so that is the one that changes.
//! A file in UTF-16 becomes one like those that Skyrim itself writes.
use crate::plugins;
use atrium_scan::settings;
use serde::{Deserialize, Serialize};
use std::borrow::Cow;

/// One setting. None as a value means that there is none.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct IniSetting {
    pub section: String,
    pub key: String,
    pub value: Option<String>,
}

/// Each byte becomes one letter, so that any text comes back as it was.
fn letters(bytes: &[u8]) -> String {
    bytes.iter().copied().map(char::from).collect()
}
fn plain(bytes: &[u8]) -> Cow<'_, [u8]> {
    match bytes.starts_with(b"\xFF\xFE") {
        true => plugins::encode(&plugins::decode(bytes)).into(),
        false => bytes.into(),
    }
}

/// All settings in the order of their sections and keys.
pub(crate) fn read(text: &str) -> Vec<IniSetting> {
    let all = settings("", text).unwrap_or_default().into_iter();
    all.map(|setting| IniSetting {
        section: setting.section.into(),
        key: setting.key.into(),
        value: setting.after.map(Into::into),
    })
    .collect()
}

/// What has to be set in `old` to say the same as `new`. None if they cannot be compared.
pub(crate) fn difference(old: &[u8], new: &[u8]) -> Option<Vec<(String, String, Option<Vec<u8>>)>> {
    let bytes = |text: &str| text.chars().map(|c| c as u8).collect();
    let (old, new) = (letters(&plain(old)), letters(&plain(new)));
    let all = settings(&old, &new).ok()?.into_iter();
    let all = all.map(|s| (s.section.into(), s.key.into(), s.after.map(bytes)));
    Some(all.collect())
}

pub(crate) fn set(text: &mut Vec<u8>, section: &str, key: &str, value: Option<&[u8]>) {
    if let Cow::Owned(plain) = plain(text) {
        *text = plain;
    }
    let is = |a: &[u8], b: &str| letters(a.trim_ascii()).eq_ignore_ascii_case(b.trim());
    let end: &[u8] = match text.windows(2).any(|two| two == b"\r\n") || !text.contains(&b'\n') {
        true => b"\r\n",
        false => b"\n",
    };
    let line = value.map(|value| [key.trim().as_bytes(), b"=", value, end].concat());

    let mut out = Vec::with_capacity(text.len() + 64);
    let (mut inside, mut found, mut done) = (section.trim().is_empty(), false, false);
    // Where a new key goes: behind the last line of the section that says something.
    let mut last = 0;
    let start = text.strip_prefix(b"\xEF\xBB\xBF").map_or(0, |_| 3);
    out.extend_from_slice(&text[..start]);
    for raw in text[start..].split_inclusive(|byte| *byte == b'\n') {
        let line_text = raw.trim_ascii();
        let title = line_text.strip_prefix(b"[");
        if let Some(title) = title {
            if inside && !found {
                // Several sections can have the same name, and the first one has the key or gets it.
                found = true;
                last = last.max(start);
            }
            let name = title.split(|byte| *byte == b']').next().unwrap_or_default();
            inside = !found && is(name, section);
            out.extend_from_slice(raw);
            if inside {
                last = out.len();
            }
            continue;
        }
        let comment = line_text.starts_with(b";") || line_text.starts_with(b"#");
        let name = line_text
            .split(|byte| *byte == b'=')
            .next()
            .unwrap_or_default();
        if inside && !comment && !line_text.is_empty() && is(name, key) {
            // Without a value, all of them go.
            if let (Some(line), false) = (&line, done) {
                out.extend_from_slice(line);
                done = true;
            } else if line.is_some() {
                out.extend_from_slice(raw);
            }
            last = out.len();
            continue;
        }
        out.extend_from_slice(raw);
        if inside && !line_text.is_empty() {
            last = out.len();
        }
    }
    if let (Some(line), false) = (line, done) {
        let known = found || inside;
        if !known {
            last = out.len();
        }
        let mut new = Vec::new();
        if last > start && !out[..last].ends_with(b"\n") {
            new.extend_from_slice(end);
        }
        if !known {
            if last > start {
                new.extend_from_slice(end);
            }
            new.extend([b"[", section.trim().as_bytes(), b"]", end].concat());
        }
        new.extend(line);
        out.splice(last..last, new);
    }
    *text = out;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(text: &str, section: &str, key: &str, value: Option<&str>) -> String {
        let mut bytes = text.as_bytes().to_vec();
        set(&mut bytes, section, key, value.map(str::as_bytes));
        String::from_utf8(bytes).unwrap()
    }

    #[test]
    fn a_setting_changes_and_everything_else_stays() {
        let text = "; mine\n[Display]\niSize H = 1080 ; tall\nbFull=1\n\n[Audio]\nfVol=1\n";
        for (section, key, value, expected) in [
            (
                "display",
                "ISIZE H",
                Some("1440"),
                text.replace("iSize H = 1080 ; tall", "ISIZE H=1440"),
            ),
            (
                "Display",
                "bNew",
                Some("1"),
                text.replace("bFull=1\n", "bFull=1\nbNew=1\n"),
            ),
            ("Audio", "x", Some(""), format!("{text}x=\n")),
            (
                "General",
                "s",
                Some("a"),
                format!("{text}\n[General]\ns=a\n"),
            ),
            ("Display", "bFull", None, text.replace("bFull=1\n", "")),
            ("Audio", "bFull", None, text.into()),
            ("None", "bFull", None, text.into()),
        ] {
            assert_eq!(with(text, section, key, value), expected, "{section} {key}");
        }
        assert_eq!(with("", "A", "b", Some("c")), "[A]\r\nb=c\r\n");
        assert_eq!(with("[A]", "A", "b", Some("c")), "[A]\r\nb=c\r\n");
        assert_eq!(
            with("[A]\r\nb=1", "a", "c", Some("2")),
            "[A]\r\nb=1\r\nc=2\r\n"
        );
        // The first of several equal keys and sections counts for Windows.
        let twice = "[A]\nb=1\nb=2\n[C]\n[A]\nb=3\n";
        assert_eq!(
            with(twice, "A", "b", Some("9")),
            "[A]\nb=9\nb=2\n[C]\n[A]\nb=3\n"
        );
        assert_eq!(
            with(twice, "A", "new", Some("9")),
            "[A]\nb=1\nb=2\nnew=9\n[C]\n[A]\nb=3\n"
        );
        let odd = b"\xEF\xBB\xBF[A]\r\nname=\xE9\xFF\r\n".to_vec();
        let mut text = odd.clone();
        set(&mut text, "A", "b", Some(b"1"));
        assert_eq!(text, [&odd[..], b"b=1\r\n"].concat());
    }

    #[test]
    fn a_file_of_the_launcher_in_utf_16_says_the_same() {
        let wide = |text: &str| {
            let units = text.encode_utf16().flat_map(u16::to_le_bytes);
            [b"\xFF\xFE".to_vec(), units.collect()].concat()
        };
        let text = "[A]\r\nx=1\r\nname=\u{e9}\r\n";
        let mut changed = wide(text);
        set(&mut changed, "a", "X", Some(b"2"));
        assert_eq!(changed, b"[A]\r\nX=2\r\nname=\xE9\r\n");
        assert_eq!(
            difference(b"[A]\r\nx=1\r\nname=\xE9\r\n", &wide(text)),
            Some(vec![])
        );
        let new = wide("[A]\r\nx=5\r\nname=\u{e9}\r\n");
        let x = ("A".to_owned(), "x".to_owned(), Some(b"5".to_vec()));
        assert_eq!(difference(&wide(text), &new), Some(vec![x]));
    }

    #[test]
    fn differences_can_be_applied_to_another_file() {
        let (old, new) = (b"[A]\nx=1\ny=\xE9\n", b"[A]\nx=2\nz=\xFC\n");
        let mut mine = b"[A]\n; mine\nx=1\ny=\xE9\nown=5\n".to_vec();
        for (section, key, value) in difference(old, new).unwrap() {
            set(&mut mine, &section, &key, value.as_deref());
        }
        assert_eq!(mine, b"[A]\n; mine\nx=2\nown=5\nz=\xFC\n");
    }
}
