//! INI files, read in the way of SimpleIni, which MCM Helper and most SKSE plugins use.

use std::collections::HashSet;

use crate::comments;

enum Line<'a> {
    Section(&'a str),
    Value(&'a str, &'a str),
    Other,
}

fn line(text: &str) -> Line<'_> {
    let text = text.trim();
    if text.starts_with([';', '#']) {
        return Line::Other;
    }
    if let Some(rest) = text.strip_prefix('[') {
        return rest
            .split_once(']')
            .map_or(Line::Other, |(name, _)| Line::Section(name.trim()));
    }
    match text.split_once('=') {
        Some((key, value)) if !key.is_empty() => Line::Value(key.trim_end(), value.trim_start()),
        _ => Line::Other,
    }
}

pub struct Entry<'a> {
    pub section: &'a str,
    pub key: &'a str,
    pub value: &'a str,
    /// The lines right above it, or below it if the file has them there.
    pub comment: Vec<&'a str>,
    /// The lines right above its section, and those below its headline with an empty line after
    /// them. Those at the top of a file are about the file.
    pub about: Vec<&'a str>,
}

/// Everything with a value, from top to bottom.
pub fn entries(text: &str) -> Vec<Entry<'_>> {
    let (mut section, mut comment, mut all) = ("", Vec::new(), Vec::<Entry>::new());
    // Remarks with an empty line above and below, and which setting comes next.
    let mut alone = Vec::new();
    // Remarks right below a setting, with nothing right below them, and how many are the other way.
    let (mut below, mut above, mut is_near) = (Vec::new(), 0, false);
    let (mut about, mut is_top, mut is_first) = (Vec::new(), true, false);
    // `OldKey = 1` is a setting that is switched off.
    let is_off = |line: &&str| {
        let key = line.split_once('=').map(|(key, _)| key);
        key.is_some_and(|key| key.starts_with(char::is_alphabetic) && !key.trim().contains(' '))
    };
    for text in text.trim_start_matches(BOM).lines().chain([""]) {
        match line(text) {
            Line::Value(key, value) => {
                above += usize::from(!is_near && !comment.is_empty());
                is_near = true;
                all.push(Entry {
                    section,
                    key,
                    value,
                    comment: std::mem::take(&mut comment),
                    about: about.clone(),
                });
                (is_top, is_first) = (false, false);
            }
            Line::Other if !text.trim().is_empty() => {
                comment.push(text.trim().trim_start_matches([';', '#']).trim());
            }
            other => {
                let said = std::mem::take(&mut comment);
                if matches!(other, Line::Section(_)) {
                    about = if is_top || said.last().is_some_and(is_off) {
                        Vec::new()
                    } else {
                        said.clone()
                    };
                    is_first = true;
                } else if is_first && !said.is_empty() {
                    if !said.iter().any(is_off) {
                        about.extend(&said);
                    }
                    is_first = false;
                }
                is_top = false;
                if is_near && !said.is_empty() {
                    below.push((all.len() - 1, said));
                } else if !said.is_empty() {
                    alone.push((all.len(), said));
                }
                is_near = false;
                if let Line::Section(name) = other {
                    section = name;
                }
            }
        }
    }
    // Some files have each remark below its setting. One alone can be about anything.
    if below.len() > 1 && below.len() > 2 * above {
        for (at, said) in below {
            if all[at].comment.is_empty() {
                all[at].comment = said;
            }
        }
    }
    explain_several(&mut all, &alone);
    explain_next(&mut all);
    all
}

/// An explanation can be for the next settings too, as in `Set LampX and LampY to 0 to 100`. That
/// above `LampX` is also for `LampY`, if it has its letter, or says nothing about one direction.
fn explain_next(all: &mut [Entry]) {
    const WAYS: [&str; 14] = [
        "x",
        "y",
        "z",
        "left",
        "right",
        "up",
        "down",
        "horizontal",
        "horizontally",
        "vertical",
        "vertically",
        "height",
        "width",
        "depth",
    ];
    let axis = |key: &str| key.ends_with(['X', 'Y', 'Z']).then(|| key.len() - 1);
    let keys: HashSet<_> = all.iter().map(|one| one.key.to_lowercase()).collect();
    for at in 1..all.len() {
        let (above, below) = all.split_at_mut(at);
        let (above, one) = (&above[at - 1], &mut below[0]);
        if !one.comment.is_empty() || above.section != one.section {
            continue;
        }
        let said = above.comment.join("\n").to_lowercase();
        let words = said.split(|c: char| !c.is_alphanumeric() && !"_-".contains(c));
        let words: Vec<_> = words.filter(|word| !word.is_empty()).collect();
        let place = |key: &str| words.iter().position(|word| *word == key.to_lowercase());
        // Between both there is only the name of a third one.
        let is_list = place(above.key).zip(place(one.key)).is_some_and(|(a, b)| {
            let mut between = words[a.min(b)..a.max(b)].iter();
            between.all(|word| ["and", "or"].contains(word) || keys.contains(*word))
        });
        let is_one_way = words.iter().any(|word| WAYS.contains(word));
        let is_beside = axis(one.key).is_some_and(|end| {
            above.key.get(..end) == one.key.get(..end)
                && axis(above.key) == Some(end)
                && !words.is_empty()
                && (place(&one.key[end..]).is_some() || !is_one_way)
        });
        if is_list || is_beside {
            one.comment.clone_from(&above.comment);
        }
    }
}

/// A list such as `0 - none, 1 - winter` can stand once above all settings that it is for.
fn explain_several<'a>(all: &mut [Entry<'a>], alone: &[(usize, Vec<&'a str>)]) {
    for (at, (from, said)) in alone.iter().enumerate() {
        let to = alone.get(at + 1).map_or(all.len(), |next| next.0);
        let names = comments::names(&said.join("\n"));
        let below = &mut all[*from..to];
        let section = below.first().map(|one| one.section);
        let end = below.iter().position(|one| Some(one.section) != section);
        let below = &mut below[..end.unwrap_or(to - from)];
        let is_one = |one: &Entry| {
            let is_named = |number: i64| names.iter().any(|(other, _)| *other == number);
            one.value.parse().is_ok_and(is_named)
                && !one
                    .comment
                    .iter()
                    .any(|text| text.contains(char::is_numeric))
        };
        if names.len() > 2 && below.len() > 1 && below.iter().all(is_one) {
            for one in below {
                one.about.retain(|line| !said.contains(line));
                one.comment.extend(said);
            }
        }
    }
}

/// If a key is there twice, the last one counts.
pub fn get<'a>(text: &'a str, section: &str, key: &str) -> Option<&'a str> {
    let (mut here, mut found) = (section.is_empty(), None);
    for text in text.trim_start_matches(BOM).lines() {
        match line(text) {
            Line::Section(name) => here = name.eq_ignore_ascii_case(section),
            Line::Value(name, value) if here && name.eq_ignore_ascii_case(key) => {
                found = Some(value);
            }
            _ => (),
        }
    }
    found
}

/// Sets a value, or removes its line, and leaves every other byte as it is.
pub fn set(text: &str, section: &str, key: &str, value: Option<&str>) -> String {
    let (mut lines, mut here, mut found) = (String::new(), section.is_empty(), false);
    for (at, text) in text.split_inclusive('\n').enumerate() {
        let (bom, text) = split_bom(text, at);
        lines.push_str(bom);
        match line(text) {
            Line::Section(name) => here = name.eq_ignore_ascii_case(section),
            Line::Value(name, old) if here && name.eq_ignore_ascii_case(key) => {
                found = true;
                let end = match old {
                    // Behind the space of `Key = `.
                    "" => text.trim_end_matches(['\r', '\n']).len(),
                    _ => text.trim_end().len(),
                };
                let (before, after) = (&text[..end - old.len()], &text[end..]);
                if let Some(value) = value {
                    lines.extend([before, value, after]);
                }
                continue;
            }
            _ => (),
        }
        lines.push_str(text);
    }
    match value {
        Some(value) if !found => add(&lines, section, &format!("{key}={value}"), false),
        _ => lines,
    }
}

/// Puts new lines at the top of a section, or below its last value.
pub fn add(text: &str, section: &str, new: &str, top: bool) -> String {
    let newline = if text.contains('\n') && !text.contains("\r\n") {
        "\n"
    } else {
        "\r\n"
    };
    let (bom, text) = split_bom(text, 0);
    let mut lines: Vec<_> = text.split_inclusive('\n').map(str::to_owned).collect();
    let mut here = section.is_empty();
    let mut place = here.then_some(0);
    for (at, text) in lines.iter().enumerate() {
        match line(text) {
            Line::Section(name) => {
                here = name.eq_ignore_ascii_case(section);
                if here {
                    place = Some(at + 1);
                }
            }
            Line::Value(..) if here && !top => place = Some(at + 1),
            _ => (),
        }
    }
    if let Some(last) = lines.last_mut().filter(|last| !last.ends_with('\n')) {
        last.push_str(newline);
    }
    let place = place.unwrap_or_else(|| {
        lines.push(format!("[{section}]{newline}"));
        lines.len()
    });
    let new = new.lines().map(|line| format!("{line}{newline}"));
    lines.insert(place, new.collect());
    bom.to_owned() + &lines.concat()
}

const BOM: char = '\u{feff}';

/// Only the first line can have it.
fn split_bom(text: &str, at: usize) -> (&str, &str) {
    let has = at == 0 && text.starts_with(BOM);
    text.split_at(if has { BOM.len_utf8() } else { 0 })
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = "\u{feff}; mine\r\n[Main]\r\nbOn = 1\r\n# iSize=9\r\niSize=1\r\n\r\n\
                        [Other]\r\niSize=5\r\n[main]\r\nISIZE=2";

    #[test]
    fn reads_like_the_game() {
        assert_eq!(get(FILE, "MAIN", "isize"), Some("2"));
        assert_eq!(get(FILE, "Main", "bOn"), Some("1"));
        assert_eq!(get(FILE, "Other", "bOn"), None);
        assert_eq!(get("a=1\n[x\n=2\nb\n", "", "a"), Some("1"));
    }

    #[test]
    fn a_remark_is_above_its_setting_or_below_it() {
        let said = |text: &str| {
            let all = entries(text).into_iter().map(|one| one.comment.join("+"));
            all.collect::<Vec<_>>()
        };
        let below = "[Main]\n;b=1\n;Old.\n\na=1\n;A.\n;More.\n\nc=1\n;C.\n[Other]\nd=1\n";
        assert_eq!(said(below), ["A.+More.", "C.", ""]);
        assert_eq!(said(";A.\na=1\n\n;B.\nb=1\n;End.\n"), ["A.", "B."]);
        // Without empty lines, they are above.
        assert_eq!(said("a=1\n;B.\nb=1\n;C.\nc=1\n;End."), ["", "B.", "C."]);
        assert_eq!(said("a=1\n;End."), [""]);
    }

    #[test]
    fn a_list_of_names_can_be_for_several_settings() {
        let said = |text: &str| {
            let all = entries(text).into_iter().map(|one| one.comment.join("+"));
            all.collect::<Vec<_>>()
        };
        let list = ";0 - none\n;1 - oil\n;2 - wax\n\n";
        let named = |rest: &str| said(&format!("[Main]\nx=7\n\n{list}{rest}"));
        let all = "0 - none+1 - oil+2 - wax";
        let both = ["".into(), format!("Hall+{all}"), all.into()];
        assert_eq!(named(";Hall\na=1\nb=2"), both);
        assert_eq!(named("a=1\nb=2\n[Other]\nc=9")[1..], [all, all, ""]);
        // Then it is about something else.
        assert_eq!(named("a=1\nb=3"), ["", "", ""]);
        assert_eq!(named("a=1"), ["", ""]);
        assert_eq!(named(";From 0 to 1\na=1\nb=2"), ["", "From 0 to 1", ""]);
    }

    #[test]
    fn changes_only_the_one_value() {
        let changed = set(FILE, "Main", "iSize", Some("7"));
        let expected = FILE
            .replace("iSize=1\r", "iSize=7\r")
            .replace("ISIZE=2", "ISIZE=7");
        assert_eq!(changed, expected);
        let spaces = "a =  1 \t\nb\t=\n";
        assert_eq!(set(spaces, "", "a", Some("23")), "a =  23 \t\nb\t=\n");
        assert_eq!(set(spaces, "", "b", Some("x")), "a =  1 \t\nb\t=x\n");
        assert_eq!(set("a = \r\n", "", "a", Some("x")), "a = x\r\n");
        assert_eq!(
            get(&set(FILE, "Main", "iSize", None), "Main", "iSize"),
            None
        );
        assert_eq!(
            get(&set(FILE, "Main", "iSize", None), "Other", "iSize"),
            Some("5")
        );
    }

    #[test]
    fn adds_several_lines_at_the_top_or_the_end() {
        let file = "\u{feff}# mine\n[A]\nx = [\n  \"a=b\",\n]\n[B]\ny = 1";
        let at_top = "\u{feff}# mine\n[A]\n# help\nn = 1\nx = [\n  \"a=b\",\n]\n[B]\ny = 1\n";
        assert_eq!(add(file, "a", "# help\nn = 1\n", true), at_top);
        assert_eq!(
            add(file, "", "n = 1", true)[3..],
            format!("n = 1\n{}\n", &file[3..])
        );
        assert_eq!(add(file, "B", "n = 1", false), format!("{file}\nn = 1\n"));
        assert_eq!(
            add(file, "C", "n = 1", true),
            format!("{file}\n[C]\nn = 1\n")
        );
    }

    #[test]
    fn adds_what_is_missing() {
        assert_eq!(set("", "A", "b", Some("1")), "[A]\r\nb=1\r\n");
        assert_eq!(
            set("[A]\nx=1\n\n[B]", "A", "b", Some("1")),
            "[A]\nx=1\nb=1\n\n[B]\n"
        );
        assert_eq!(set("[B]", "A", "b", Some("1")), "[B]\r\n[A]\r\nb=1\r\n");
        assert_eq!(set("[A]\nx=1\n", "A", "b", None), "[A]\nx=1\n");
    }
}
