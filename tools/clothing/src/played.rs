//! What the clothes did when Skyrim ran last, from the log of SPID. Each start of the game begins a
//! new one. The words are those of its source code from 6.8.2 to 7.3.3.
use crate::spid::{FIRST, LAST};
use serde::Serialize;
use std::collections::BTreeMap;
use std::io::{self, BufRead};

const VERSION: &str = "po3_SpellPerkItemDistributor v";
/// Then come the file, what it gave and to whom. SPID has this since 7.2.
const PERSON: &str = "Distribution for ";
/// How many names to say.
const SOME: usize = 3;

#[derive(Debug, Default, Serialize)]
pub struct Played {
    /// How many different people came near and got something from the list.
    people: usize,
    /// The last of them with different names.
    such_as: Vec<String>,
    /// What the user can repair.
    problems: Vec<&'static str>,
    notes: Vec<&'static str>,
}

pub fn played(log: impl BufRead) -> io::Result<Played> {
    let (mut version, mut is_read, mut is_old, mut came) = (None, false, false, false);
    let mut person = None;
    let mut people = BTreeMap::new();
    for (at, line) in log.split(b'\n').enumerate() {
        let line = line?;
        // Names in it can be in the code page of Windows.
        let line = String::from_utf8_lossy(&line);
        // In front is the time in brackets.
        let line = line.split_once("] ").map_or("", |(_, rest)| rest).trim();
        if let Some(number) = line.strip_prefix(VERSION) {
            version = Some(number.to_owned());
        } else if line.starts_with("INI : ") {
            is_read |= is_ours(line);
        } else if let Some((_, who)) = line.split_once(PERSON) {
            came = true;
            person = id_and_name(who);
        } else if let Some((_, place)) = line.rsplit_once(" @ ") {
            if let Some((id, name)) = person.clone().filter(|_| is_ours(place)) {
                people.insert(id, (at, name));
            }
        } else if let Some((place, why)) = line.split_once("] ") {
            // Something in one of our lines that is not in the game any more.
            let is_gone = why.contains(" FAIL - ") || why.contains(" SKIP - ");
            is_old |= is_gone && is_ours(place);
        }
    }
    let tells = version.as_deref().is_some_and(tells_of_people);
    let mut played = Played {
        people: people.len(),
        ..Played::default()
    };
    if is_old {
        played.problems.push(
            "The mods have changed since you saved the clothes, so some people got nothing. Save \
             them again",
        );
    }
    let note = match version {
        None => Some("SPID wrote nothing about people into its log"),
        Some(_) if !is_read => Some("Your clothes were not in the game yet"),
        Some(_) if !tells => Some("Only SPID 7.2 and newer say who got something"),
        Some(_) if !came => Some("No people came near"),
        Some(_) if people.is_empty() => Some("Nobody with new clothes came near"),
        Some(_) => None,
    };
    played.notes.extend(note);
    let mut last: Vec<_> = people.into_values().collect();
    last.sort_by(|a, b| b.cmp(a));
    for (_, name) in last {
        let is_plain = !name.is_empty() && !name.contains(['\\', char::REPLACEMENT_CHARACTER]);
        if is_plain && !played.such_as.contains(&name) && played.such_as.len() < SOME {
            played.such_as.push(name);
        }
    }
    Ok(played)
}

fn is_ours(place: &str) -> bool {
    [FIRST, LAST].iter().any(|file| place.ends_with(file))
}

/// `7.3.3` or newer versions of it.
fn tells_of_people(version: &str) -> bool {
    let mut numbers = version.split('.').map_while(|number| number.parse().ok());
    (numbers.next(), numbers.next()) >= (Some(7), Some(2))
}

/// From `"Hulda" [ACHR:0001A67C] (Base: Hulda "Hulda" [NPC_:00013BA3])`. Names and EditorIDs can be
/// missing.
fn id_and_name(who: &str) -> Option<(u32, String)> {
    let (actor, _) = who.split_once(" (Base: ").unwrap_or((who, ""));
    let (_, id) = actor.rsplit_once(':')?;
    let id = u32::from_str_radix(id.trim_end_matches(']'), 16).ok()?;
    let name = who
        .split_once('"')
        .and_then(|(_, rest)| rest.split_once("\" ["));
    Some((id, name.map_or(String::new(), |(name, _)| name.to_owned())))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    const START: [&str; 5] = [
        "po3_SpellPerkItemDistributor v7.3.3",
        "Log level: info",
        "3 matching inis found",
        "\tINI : Data\\!Atrium clothing_DISTR.ini",
        "\tINI : Data\\~Atrium clothing_DISTR.ini",
    ];

    fn of(lines: &[&str]) -> Value {
        let line = |line: &&str| format!("[21:40:07:123] {line}\r\n");
        let log: String = lines.iter().map(line).collect();
        serde_json::to_value(played(log.as_bytes()).unwrap()).unwrap()
    }

    #[test]
    fn it_says_who_got_something() {
        let ours = "[📦] \t\tSet \"Red Set\" [OTFT:FE000801] @ ~Atrium clothing_DISTR.ini";
        let other = "[📦] \t\tSteel [OTFT:0001E718] @ Mod_DISTR.ini";
        let mut log = START.to_vec();
        for (who, what) in [
            // SPID first says "Nothing", and the outfit comes after that.
            (
                "\"Hulda\" [ACHR:0001A67C] (Base: Hulda \"Hulda\" [NPC_:00013BA3])",
                ours,
            ),
            // Three names are enough, and he came before the others.
            (
                "\"Belethor\" [ACHR:0001A67B] (Base: Belethor \"Belethor\" [NPC_:00013BA1])",
                ours,
            ),
            (
                "\"Guard: Riften\" [ACHR:FF000801] (Base: Guard \"Guard\" [NPC_:FF000802])",
                ours,
            ),
            (
                "\"Guard: Riften\" [ACHR:FF000803] (Base: Guard \"Guard\" [NPC_:FF000804])",
                ours,
            ),
            (
                "Ref \"Ysolda\" [ACHR:0001A69A] (Base: Ysolda \"Ysolda\" [NPC_:00013BAB])",
                other,
            ),
            ("[ACHR:0001A675] (Base: \"Carlotta\" [NPC_:FF001226])", ours),
            (
                "\"J\\x{e4}rl\" [ACHR:0001A676] (Base: Jarl [NPC_:00013B9A])",
                ours,
            ),
            ("[ACHR:0001A677]", ours),
        ] {
            let person = [
                format!("[📦] Distribution for {who}"),
                "[📦] \tNothing".into(),
            ];
            let person = person.map(|line| &*line.leak());
            log.extend(person.into_iter().chain(["[📦] \tOTFT", what]));
        }
        // Somebody comes near more than once.
        log.extend_from_within(START.len()..START.len() + 4);
        let names = json!(["Hulda", "Carlotta", "Guard: Riften"]);
        let expected = json!({"people": 7, "such_as": names, "problems": [], "notes": []});
        assert_eq!(of(&log), expected);
        let first = START.len() + 4 * 4;
        let nobody = of(&[&START[..], &log[first..first + 4]].concat());
        assert_eq!(
            nobody["notes"],
            json!(["Nobody with new clothes came near"])
        );
    }

    #[test]
    fn it_says_why_it_knows_nothing() {
        let notes = |lines: &[&str]| of(lines)["notes"][0].as_str().unwrap().to_owned();
        assert_eq!(notes(&START), "No people came near");
        assert!(notes(&START[..3]).contains("not in the game yet"));
        assert!(notes(&[]).contains("wrote nothing"));
        for (version, tells) in [
            ("6.8.2", false),
            ("7.1.3", false),
            ("7.2.0", true),
            ("7.10.0", true),
            ("8.0.0", true),
        ] {
            let first = format!("po3_SpellPerkItemDistributor v{version}");
            let note = notes(&[&[&*first], &START[1..]].concat());
            assert_eq!(!note.contains("7.2 and newer"), tells, "{version}");
        }
    }

    #[test]
    fn it_says_what_to_repair() {
        let with = |line| of(&[&START[..], &[line]].concat())["problems"].clone();
        for (line, is_problem) in [
            (
                "\t\t[~Atrium clothing_DISTR.ini] Filter [0x1A] (A.esp) SKIP - formID doesn't exist",
                true,
            ),
            (
                "\t\t[!Atrium clothing_DISTR.ini] Filter (A.esp) SKIP - mod cannot be found",
                true,
            ),
            (
                "\t[~Atrium clothing_DISTR.ini] [0x801] (A.esp) FAIL - formID doesn't exist",
                true,
            ),
            (
                "\t[Mod_DISTR.ini] [0x801] (A.esp) FAIL - formID doesn't exist",
                false,
            ),
            (
                "\t[~Atrium clothing_DISTR.ini] Inferred Form is a Package",
                false,
            ),
        ] {
            let problems = with(line);
            assert_eq!(
                problems.as_array().unwrap().len(),
                usize::from(is_problem),
                "{line}"
            );
        }
    }
}
