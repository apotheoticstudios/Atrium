//! What the part in the game did when Skyrim ran last, from its log. Each start of the game begins a
//! new one.
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

/// What the engine writes, see `engine/src/main.cpp`. A test compares the two.
const KNOWN: &str = " adults are known, and ";
const NOTHING: &str = "Nobody gets anything: ";
const TOO_OLD: &str = "Skyrim 1.6.1170 or newer is needed.";
const GONE: &str = " textures of the list are not there any more.";
const NEW: &str = " is not in the list, so NPCs that it changes get nothing.";
const AS_PLANNED: [&str; 3] = [
    "OBody NG or AutoBody AE is there, so the shapes are left to it.",
    "OSkin NG is there, so the skins are left to it.",
    "Skyrim 1.7 gets no tattoos yet, since RaceMenu can stop the game there.",
];
const AGAIN: &str = "Save the looks again";
/// How many names and plugins to say.
const SOME: usize = 3;

#[derive(Serialize)]
pub struct Played {
    /// How many different people came near and had a look.
    people: usize,
    /// The last of them with different names.
    such_as: Vec<String>,
    /// All with different names, with what they had. The last one comes first.
    met: Vec<Met>,
    /// What the user can repair.
    problems: Vec<String>,
    notes: Vec<String>,
}

#[derive(Serialize)]
struct Met {
    name: String,
    /// "Slim with Fair and a tattoo"
    look: String,
}

/// Names of old plugins are in Windows-1252 in the game too, beside ours in UTF-8, often in one line.
/// Both are read as `atrium_plugins` does, so that a page finds them by their name.
pub fn text(log: &[u8]) -> String {
    let mut text = String::new();
    for part in log.utf8_chunks() {
        text += part.valid();
        text.extend(part.invalid().iter().map(|byte| char::from(*byte)));
    }
    text
}

pub fn played(log: &str) -> Played {
    let mut people = BTreeMap::new();
    let (mut problems, mut notes, mut new) = (Vec::new(), Vec::new(), Vec::new());
    let mut has_list = false;
    // The last line is only half there if the game crashed while it wrote, or still writes.
    let log = log.rfind('\n').map_or("", |end| &log[..=end]);
    // In front are the time, the thread and the kind, each in brackets.
    let lines = log.lines().map(|line| {
        let after = |line: &'_ str| line.split_once("] ").map(|(_, rest)| rest.to_owned());
        (0..3).try_fold(line.to_owned(), |line, _| after(&line))
    });
    for (at, line) in lines.enumerate() {
        let Some(line) = line else {
            continue;
        };
        if line.contains(KNOWN) {
            has_list = true;
        } else if let Some(why) = line.strip_prefix(NOTHING) {
            problems.push(format!("Nobody got a look: {why}"));
        } else if line == TOO_OLD {
            problems.push(format!("Nobody got a look: {line}"));
        } else if let Some((count, _)) = line.split_once(GONE) {
            let gone = match count {
                "1" => "1 picture of a skin or tattoo is gone".into(),
                _ => format!("{count} pictures of skins or tattoos are gone"),
            };
            problems.push(format!("{gone}. {AGAIN}"));
        } else if let Some((plugin, _)) = line.split_once(NEW) {
            new.push(plugin.to_owned());
        } else if AS_PLANNED.contains(&&*line) {
            notes.push(line);
        } else if let Some((id, name, look)) = person(&line) {
            match look {
                "nothing" => _ = people.remove(&id),
                _ => _ = people.insert(id, (at, name.trim().to_owned(), readable(look))),
            }
        }
    }
    if !new.is_empty() {
        let others = new.len().saturating_sub(SOME);
        let mut names = new[..new.len() - others].join(", ");
        if others > 0 {
            names += &format!(" and {others} more");
        }
        problems.push(format!(
            "People of new plugins got nothing: {names}. {AGAIN}"
        ));
    }
    if has_list && people.is_empty() && problems.is_empty() {
        notes.push("Nobody with a look came near".into());
    }
    let mut last: Vec<_> = people.values().collect();
    last.sort_by(|a, b| b.cmp(a));
    let mut names = BTreeSet::new();
    last.retain(|(_, name, _)| !name.is_empty() && names.insert(name));
    let met = last.into_iter().map(|(_, name, look)| Met {
        name: name.clone(),
        look: look.clone(),
    });
    let met: Vec<_> = met.collect();
    Played {
        people: people.len(),
        such_as: met.iter().take(SOME).map(|one| one.name.clone()).collect(),
        met,
        problems,
        notes,
    }
}

/// From `shape "Slim" skin "Fair" paint textures\a.dds`.
fn readable(look: &str) -> String {
    let named = |look: &str, what: &str| -> Option<(String, String)> {
        let (name, rest) = look
            .strip_prefix(what)?
            .strip_prefix(" \"")?
            .split_once('"')?;
        Some((name.to_owned(), rest.trim_start().to_owned()))
    };
    let (shape, look) = named(look, "shape").unwrap_or((String::new(), look.to_owned()));
    let (skin, look) = named(&look, "skin").unwrap_or((String::new(), look));
    let tattoos = match look.matches(".dds").count() {
        0 => String::new(),
        1 => "a tattoo".into(),
        many => format!("{many} tattoos"),
    };
    let others = [skin, tattoos].into_iter().filter(|one| !one.is_empty());
    let others = others.collect::<Vec<_>>().join(" and ");
    let all = [shape, others].into_iter().filter(|one| !one.is_empty());
    all.collect::<Vec<_>>().join(" with ")
}

/// The number, the name and the look, from `Ysolda 0001A69A: shape "Slim"`.
fn person(line: &str) -> Option<(u32, &str, &str)> {
    let at = line.match_indices(": ").find_map(|(at, _)| {
        let id = line.get(at.checked_sub(8)?..at)?;
        let id = u32::from_str_radix(id, 16).ok()?;
        Some((id, line[..at - 8].strip_suffix(' ')?, &line[at + 2..]))
    });
    // The player is not one of them.
    at.filter(|(id, ..)| *id != 0x14)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_engine_writes_what_this_looks_for() {
        let engine = include_str!("../engine/src/main.cpp");
        let all = [KNOWN, NOTHING, TOO_OLD, GONE, NEW];
        for text in all.iter().chain(&AS_PLANNED) {
            assert!(engine.contains(text), "{text}");
        }
        assert!(engine.contains("\"{} {:08X}:{}\", a_actor->GetName()"));
    }

    fn of(lines: &[&str]) -> serde_json::Value {
        let line = |line: &&str| format!("[21:40:07.123] [ 412 ] [I] {line}\r\n");
        let log: String = lines.iter().map(line).collect();
        serde_json::to_value(played(&log)).unwrap()
    }

    #[test]
    fn it_says_who_got_a_look() {
        let log = [
            "AtriumLooks v1.0.0",
            "2104 adults are known, and 1900 of them have a look.",
            "Hulda 00013BA3: shape \"Slim\"",
            "Whiterun Guard FF000801: shape \"Slim\" skin \"Fair\"",
            "Whiterun Guard FF000802: shape \"Slim\"",
            "0001A69A: Body [Ovl5] shows textures\\a.dds",
            "Mila 0001A6D8: nothing",
            " 0001A6D9: skin \"Fair\"",
            "Own 00000014: shape \"Slim\"",
            "Ysolda 0001A69A: shape \"Slim: more\" paint textures\\a.dds",
            "0001A69A keeps the skin of their own, textures\\b.dds",
            "Hulda 00013BA3: shape \"Slim\"",
            "Ysolda 0001A69A: shape \"Slim: more\" paint textures\\a.dds",
            "Carlotta 0001A675: skin \"Fair\"",
            "Carlotta 0001A675: nothing",
            "   00013BA4: shape \"Slim\"",
            "Whiterun Guard  FF000803: shape \"Slim\"",
            "Whiterun Guard FF000804: shape \"Slim\"",
        ];
        let expected = serde_json::json!({
            "people": 8, "such_as": ["Whiterun Guard", "Ysolda", "Hulda"],
            "met": [
                { "name": "Whiterun Guard", "look": "Slim" },
                { "name": "Ysolda", "look": "Slim: more with a tattoo" },
                { "name": "Hulda", "look": "Slim" },
            ],
            "problems": [], "notes": []
        });
        assert_eq!(of(&log), expected);
        let nobody = of(&log[..2]);
        assert_eq!(nobody["notes"][0], "Nobody with a look came near");
        // The game may still be writing it.
        assert_eq!(of(&[])["notes"], serde_json::json!([]));
        let half = "[21:40:07.123] [ 412 ] [I] Hulda 00013BA3: shape \"Sl";
        assert_eq!(played(half).people, 0);
        assert_eq!(played(&format!("{half}im\"\n")).met[0].look, "Slim");
    }

    #[test]
    fn old_names_and_ours_are_read_from_one_line() {
        let log = b"\xC9lise J\xE4rl 0001A6D9: shape \"Gr\xC3\xB6\xC3\x9Fer\"";
        assert_eq!(text(log), "Élise Järl 0001A6D9: shape \"Größer\"");
    }

    #[test]
    fn a_look_is_said_in_words() {
        let all = [
            ("shape \"Slim\" skin \"Fair\"", "Slim with Fair"),
            ("skin \"Fair\"", "Fair"),
            ("paint textures\\war paint\\a.dds", "a tattoo"),
            (
                "shape \"S\" skin \"F\" paint textures\\a.dds paint textures\\b.dds",
                "S with F and 2 tattoos",
            ),
        ];
        for (log, words) in all {
            assert_eq!(readable(log), words);
        }
    }

    #[test]
    fn it_says_what_to_repair() {
        let log = [
            AS_PLANNED[1],
            "3 textures of the list are not there any more. Save the looks again.",
            "A.esp is not in the list, so NPCs that it changes get nothing. Save the looks again.",
            "B.esp is not in the list, so NPCs that it changes get nothing. Save the looks again.",
            "C.esp is not in the list, so NPCs that it changes get nothing. Save the looks again.",
            "D.esp is not in the list, so NPCs that it changes get nothing. Save the looks again.",
            "2104 adults are known, and 1900 of them have a look.",
        ];
        let played = of(&log);
        assert_eq!(played["notes"], serde_json::json!([AS_PLANNED[1]]));
        let expected = [
            "3 pictures of skins or tattoos are gone. Save the looks again",
            "People of new plugins got nothing: A.esp, B.esp, C.esp and 1 more. Save the looks again",
        ];
        assert_eq!(played["problems"], serde_json::json!(expected));
        let one = of(&["1 textures of the list are not there any more. Save the looks again."]);
        let expected = "1 picture of a skin or tattoo is gone. Save the looks again";
        assert_eq!(one["problems"][0], expected);
        let without = of(&["Nobody gets anything: RaceMenu is not there."]);
        let expected = ["Nobody got a look: RaceMenu is not there."];
        assert_eq!(without["problems"], serde_json::json!(expected));
        assert_eq!(
            of(&[TOO_OLD])["problems"][0],
            format!("Nobody got a look: {TOO_OLD}")
        );
    }
}
