//! Compares two versions of a small text file.
use crate::{key, Failure, Result};
use std::collections::{BTreeMap, HashMap};

const MAX_TEXT: usize = 256 * 1024;
/// shortcut: beyond this many changed lines, everything from the first to the last change counts as
/// replaced. Search from both ends (the paper's second method) if people need more.
const MAX_CHANGES: i32 = 2000;

/// A line of the earlier text, the later text or both, with its number there. Numbers begin at 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Line<'a> {
    /// None if the line was added.
    pub before: Option<u32>,
    /// None if the line was removed.
    pub after: Option<u32>,
    pub text: &'a str,
}

/// A value of an INI file that is not the same.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Setting<'a> {
    pub section: &'a str,
    pub key: &'a str,
    /// None if the setting was added.
    pub before: Option<&'a str>,
    /// None if the setting was removed.
    pub after: Option<&'a str>,
}

/// All lines of both texts in their order. How a line ends does not count.
pub fn lines<'a>(before: &'a str, after: &'a str) -> Result<Vec<Line<'a>>> {
    let old: Vec<&str> = checked(before)?.lines().collect();
    let new: Vec<&str> = checked(after)?.lines().collect();
    let start = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
    let backwards = old[start..].iter().rev().zip(new[start..].iter().rev());
    let end = backwards.take_while(|(a, b)| a == b).count();
    let middle = common(&old[start..old.len() - end], &new[start..new.len() - end]);

    // Where the same line is in both, followed by the end of both.
    let mut same: Vec<_> = (0..start).map(|at| (at, at)).collect();
    same.extend(middle.into_iter().map(|(a, b)| (start + a, start + b)));
    same.extend(
        (0..=end)
            .rev()
            .map(|left| (old.len() - left, new.len() - left)),
    );
    let line = |before: Option<usize>, after: Option<usize>, text| {
        let number = |at: usize| at as u32 + 1;
        Line {
            before: before.map(number),
            after: after.map(number),
            text,
        }
    };
    let (mut all, mut a, mut b) = (Vec::new(), 0, 0);
    for (next_a, next_b) in same {
        all.extend((a..next_a).map(|at| line(Some(at), None, old[at])));
        all.extend((b..next_b).map(|at| line(None, Some(at), new[at])));
        if let Some(text) = old.get(next_a) {
            all.push(line(Some(next_a), Some(next_b), text));
        }
        (a, b) = (next_a + 1, next_b + 1);
    }
    Ok(all)
}

/// The positions of as many equal lines as possible, in order. This is the first method of Myers,
/// "An O(ND) Difference Algorithm and Its Variations" (1986), with its names: after `d` changes,
/// `x` and `y` are positions in the old and the new lines, and `k` is x - y.
fn common(old: &[&str], new: &[&str]) -> Vec<(usize, usize)> {
    let (n, m) = (old.len() as i32, new.len() as i32);
    let most = (n + m).min(MAX_CHANGES);
    // The furthest x for each k from -most - 1 to most + 1, now and before each change.
    let mut furthest = vec![0; 2 * most as usize + 3];
    let mut steps: Vec<Vec<i32>> = Vec::new();
    'search: loop {
        let d = steps.len() as i32;
        if d > most {
            return Vec::new();
        }
        let step = furthest[(most - d) as usize..=(most + d + 2) as usize].to_vec();
        for k in (-d..=d).step_by(2) {
            let from = origin(&step, d, k);
            let mut x = step[(from + d + 1) as usize] + i32::from(from < k);
            while x < n && x - k < m && old[x as usize] == new[(x - k) as usize] {
                x += 1;
            }
            furthest[(k + most + 1) as usize] = x;
            if x >= n && x - k >= m {
                steps.push(step);
                break 'search;
            }
        }
        steps.push(step);
    }
    // Back from the end of both, change by change.
    let mut same = Vec::new();
    let (mut x, mut y) = (n, m);
    for (d, step) in steps.iter().enumerate().rev() {
        let d = d as i32;
        let from = origin(step, d, x - y);
        let from_x = step[(from + d + 1) as usize];
        while x > from_x && y > from_x - from {
            (x, y) = (x - 1, y - 1);
            same.push((x as usize, y as usize));
        }
        (x, y) = (from_x, from_x - from);
    }
    same.reverse();
    same
}

/// The k from which change number `d` leads to `k`: from below by removing a line, from above by
/// adding one. `step` has the furthest x before that change, from k = -d - 1 on.
fn origin(step: &[i32], d: i32, k: i32) -> i32 {
    let x = |k: i32| step[(k + d + 1) as usize];
    if k == -d || (k != d && x(k - 1) < x(k + 1)) {
        k + 1
    } else {
        k - 1
    }
}

/// The settings of an INI file that are not the same, by section and key. Comments, blank lines,
/// order and the case of names do not count. A comment behind a value is part of the value.
///
/// A key can be there several times. Its values that both texts have are left out. If one is left
/// on each side, that is a change, otherwise the rest was removed and added.
pub fn settings<'a>(before: &'a str, after: &'a str) -> Result<Vec<Setting<'a>>> {
    let mut sections: BTreeMap<_, BTreeMap<_, [Vec<Setting>; 2]>> = BTreeMap::new();
    for (side, text) in [before, after].into_iter().enumerate() {
        let mut section = "";
        let mut keys = sections.entry(String::new()).or_default();
        for line in checked(text)?.lines().map(str::trim) {
            if line.is_empty() || line.starts_with([';', '#']) {
                continue;
            }
            let title = line.strip_prefix('[').and_then(|rest| rest.split_once(']'));
            if let Some((name, _)) = title {
                section = name.trim();
                keys = sections.entry(key(section)).or_default();
                continue;
            }
            let (name, value) = line.split_once('=').unwrap_or((line, ""));
            let (name, value) = (name.trim(), Some(value.trim()));
            let setting = Setting {
                section,
                key: name,
                before: value.filter(|_| side == 0),
                after: value.filter(|_| side == 1),
            };
            keys.entry(key(name)).or_default()[side].push(setting);
        }
    }
    let mut all = Vec::new();
    for [mut old, mut new] in sections.into_values().flat_map(BTreeMap::into_values) {
        let mut more: HashMap<_, usize> = HashMap::new();
        for setting in &new {
            *more.entry(setting.after).or_default() += 1;
        }
        let mut take = |value| {
            let count = more.get_mut(&value).filter(|count| **count > 0);
            count.map(|count| *count -= 1).is_some()
        };
        old.retain(|setting| !take(setting.before));
        new.retain(|setting| take(setting.after));
        if let ([old], [new]) = (&old[..], &mut new[..]) {
            new.before = old.before;
        } else {
            all.append(&mut old);
        }
        all.append(&mut new);
    }
    Ok(all)
}

fn checked(text: &str) -> Result<&str> {
    if text.len() > MAX_TEXT {
        return Err(Failure::new(
            "TOO_LARGE",
            "This file is too large to compare its lines here. Open both versions in a text editor.",
        ));
    }
    Ok(text.strip_prefix('\u{FEFF}').unwrap_or(text))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One sign for each line: removed, added or the same.
    fn signs(before: &str, after: &str) -> String {
        let lines = lines(before, after).unwrap();
        let sign = |line: &Line| match (line.before, line.after) {
            (Some(_), None) => '-',
            (None, Some(_)) => '+',
            _ => '=',
        };
        lines.iter().map(sign).collect()
    }

    #[test]
    fn lines_are_removed_added_or_the_same() {
        let before = "[Display]\niSize W=1920\niSize H=1080\n\nbFull=1\n";
        let after = "[Display]\r\niSize W=2560\r\niSize H=1080\r\nbFull=1\r\nnew";
        let line = |before, after, text| Line {
            before,
            after,
            text,
        };
        let expected = [
            line(Some(1), Some(1), "[Display]"),
            line(Some(2), None, "iSize W=1920"),
            line(None, Some(2), "iSize W=2560"),
            line(Some(3), Some(3), "iSize H=1080"),
            line(Some(4), None, ""),
            line(Some(5), Some(4), "bFull=1"),
            line(None, Some(5), "new"),
        ];
        assert_eq!(lines(before, after).unwrap(), expected);
        assert_eq!(lines(after, "\u{FEFF}").unwrap().len(), 5);
        for (before, after, expected) in [
            ("", "", ""),
            ("a", "a\n", "="),
            ("", "a\nb", "++"),
            ("a\nb", "", "--"),
            ("a\na\na", "a", "=--"),
            ("a\nb\nc\na\nb\nb\na", "c\nb\na\nb\na\nc", "--=+==-=+"),
        ] {
            assert_eq!(signs(before, after), expected, "{before:?} {after:?}");
        }
    }

    /// Against the plain way with a table of all pairs, which is too slow for real files.
    #[test]
    fn no_shorter_list_of_changes_exists() {
        let mut seed = 1u64;
        let mut random = |below: u64| {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (seed >> 33) % below
        };
        for _ in 0..2000 {
            let kinds = random(5) + 1;
            let mut text = || {
                let count = random(12);
                (0..count)
                    .map(|_| format!("{}\n", random(kinds)))
                    .collect::<String>()
            };
            let (before, after) = (text(), text());
            let (old, new): (Vec<_>, Vec<_>) = (before.lines().collect(), after.lines().collect());
            let mut best = vec![vec![0; new.len() + 1]; old.len() + 1];
            for (a, old) in old.iter().enumerate() {
                for (b, new) in new.iter().enumerate() {
                    best[a + 1][b + 1] = if old == new {
                        best[a][b] + 1
                    } else {
                        best[a][b + 1].max(best[a + 1][b])
                    };
                }
            }
            let lines = lines(&before, &after).unwrap();
            let same = lines
                .iter()
                .filter(|line| line.before.is_some() && line.after.is_some());
            assert_eq!(
                same.count(),
                best[old.len()][new.len()],
                "{before:?} {after:?}"
            );
            // Each side is complete and in order.
            let left = lines
                .iter()
                .filter_map(|line| Some((line.before?, line.text)));
            assert!(left.eq((1..).zip(old)));
            let right = lines
                .iter()
                .filter_map(|line| Some((line.after?, line.text)));
            assert!(right.eq((1..).zip(new)));
        }
    }

    #[test]
    fn large_and_very_different_texts_have_an_end() {
        let text = |name: &str, count: usize| {
            (0..count)
                .map(|at| format!("{name}{at}\n"))
                .collect::<String>()
        };
        // 2,000 changes are still told apart, more are not.
        let (few, many) = (text("a", 1000), text("a", 1001));
        let with = |text: &str| format!("start\n{}same\n{text}end", text.replace('a', "b"));
        let kept = |before: &str, after: &str| signs(before, after).matches('=').count();
        assert_eq!(kept(&with(&text("a", 500)), &with(&text("c", 500))), 3);
        assert_eq!(
            kept(
                &format!("x\n{few}same\ny"),
                &format!("x\nsame\n{}y", few.replace('a', "b"))
            ),
            3
        );
        assert_eq!(
            kept(
                &format!("x\n{many}same\ny"),
                &format!("x\nsame\n{}y", many.replace('a', "b"))
            ),
            2
        );
        let full = "\n".repeat(MAX_TEXT);
        assert_eq!(lines(&full, &full).unwrap().len(), MAX_TEXT);
        assert_eq!(kept(&full, &"a\n".repeat(MAX_TEXT / 2)), 0);
        assert_eq!(
            lines(&format!("{full}\n"), "").unwrap_err().code,
            "TOO_LARGE"
        );
        assert_eq!(
            settings("", &format!("{full}\n")).unwrap_err().code,
            "TOO_LARGE"
        );
    }

    #[test]
    fn settings_are_compared_by_section_and_key() {
        let before = "\u{FEFF}first=1\n[Display]\niSize W=1920\niSize H = 1080\n; a note\n[Audio]\nfVolume=1.0\nbOld\n";
        let after = "first=1\r\n\r\n[AUDIO] ; loud\r\nfvolume=0.5\r\n[display]\r\n# other\r\niSize h=1080\r\niSize W=2560 ; wide\r\nbNew=\r\n";
        let setting = |section, key, before, after| Setting {
            section,
            key,
            before,
            after,
        };
        let expected = [
            setting("Audio", "bOld", Some(""), None),
            setting("AUDIO", "fvolume", Some("1.0"), Some("0.5")),
            setting("display", "bNew", None, Some("")),
            setting("display", "iSize W", Some("1920"), Some("2560 ; wide")),
        ];
        assert_eq!(settings(before, after).unwrap(), expected);
        assert_eq!(settings(after, after).unwrap(), []);
        assert_eq!(
            settings(
                "a=1\nnot closed [\n[open\nb=c=d",
                "a = 1\n[OPEN\nB=c=d\nNot Closed ["
            )
            .unwrap(),
            []
        );
    }

    #[test]
    fn repeated_keys_are_compared_as_a_set_of_values() {
        let changes = |before: &str, after: &str| -> Vec<(Option<String>, Option<String>)> {
            let all = settings(before, after).unwrap();
            assert!(all
                .iter()
                .all(|setting| (setting.section, setting.key) == ("Spells", "Spell")));
            all.iter()
                .map(|setting| {
                    (
                        setting.before.map(str::to_owned),
                        setting.after.map(str::to_owned),
                    )
                })
                .collect()
        };
        let text = |values: &[&str]| {
            values
                .iter()
                .map(|value| format!("[Spells]\nSpell={value}\n"))
                .collect::<String>()
        };
        let some = |text: &str| Some(text.to_owned());
        assert_eq!(
            changes(&text(&["a", "b", "b"]), &text(&["b", "a", "b"])),
            []
        );
        assert_eq!(
            changes(&text(&["a", "b", "c"]), &text(&["c", "a", "x"])),
            [(some("b"), some("x"))]
        );
        assert_eq!(
            changes(&text(&["a", "a"]), &text(&["a"])),
            [(some("a"), None)]
        );
        assert_eq!(
            changes(&text(&["a", "b", "c"]), &text(&["c", "x"])),
            [(some("a"), None), (some("b"), None), (None, some("x"))]
        );
        // Compared one by one, this many values would take minutes.
        let many = "a=1\n".repeat(MAX_TEXT / 4);
        assert_eq!(settings(&many, &many).unwrap(), []);
        // With a copy of its section for every key, this text would take gigabytes.
        let keys: String = (0..20_000).map(|at| format!("{at}\n")).collect();
        let long = format!("[{}]\n{keys}", "x".repeat(MAX_TEXT / 2));
        assert_eq!(settings("", &long).unwrap().len(), 20_000);
    }
}
