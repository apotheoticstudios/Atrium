//! What the clothes did when Skyrim ran last, from the log of SPID. Each start of the game begins a
//! new one. The words are those of its source code from 6.8.2 to 7.3.3.
use crate::spid::{FIRST, LAST};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap};
use std::io::{self, BufRead};

const VERSION: &str = "po3_SpellPerkItemDistributor v";
/// Then come the file, what it gave and to whom. SPID has this since 7.2.
const PERSON: &str = "Distribution for ";
/// How many names to say.
const SOME: usize = 3;
/// The same for those with a problem.
const MANY: usize = 50;

#[derive(Debug, Default, Serialize)]
pub struct Played {
    /// How many different people came near and got something from the list.
    people: usize,
    /// The last of them with different names.
    such_as: Vec<String>,
    /// Everybody who came near, also without anything from the list. The last one comes first.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    near: Vec<String>,
    /// What the user can repair.
    problems: Vec<&'static str>,
    notes: Vec<&'static str>,
    /// Who stood there with nothing on, because an outfit is empty.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    naked: Vec<Naked>,
    /// Who kept their clothes, because an outfit is not made for their race.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    refused: Vec<String>,
}

/// The log does not say who is a child, so the window only shows those that it knows as adults.
#[derive(Debug, Default, Serialize)]
struct Naked {
    /// The file with the rule that gives it to them, if the log says so.
    #[serde(skip_serializing_if = "Option::is_none")]
    file: Option<String>,
    names: Vec<String>,
}

/// Different names, and not more than this.
fn some_of(names: impl Iterator<Item = String>, most: usize) -> Vec<String> {
    let mut some = Vec::new();
    for name in names {
        let is_plain = !name.is_empty() && !name.contains(['\\', char::REPLACEMENT_CHARACTER]);
        if some.len() < most && is_plain && !some.contains(&name) {
            some.push(name);
        }
    }
    some
}

pub fn played(log: impl BufRead) -> io::Result<Played> {
    let (mut version, mut is_read, mut is_old, mut came) = (None, false, false, false);
    let mut near = HashMap::new();
    let mut person = None;
    let mut people = BTreeMap::new();
    // Who has an empty outfit, whom an outfit did not fit, and from which file somebody has theirs.
    let (mut empty, mut refused) = (BTreeMap::new(), BTreeMap::new());
    let mut dressed: HashMap<u32, String> = HashMap::new();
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
            near.extend(person.clone().map(|(_, name)| (name, at)));
        } else if let Some((_, place)) = line.rsplit_once(" @ ") {
            let Some((id, name)) = person.clone() else {
                continue;
            };
            if line.contains(" [OTFT:") {
                dressed.insert(id, place.to_owned());
            }
            if is_ours(place) {
                people.insert(id, (at, name));
            }
        } else if let Some((_, who)) = line
            .split_once(" is empty - ")
            .filter(|(_, who)| who.ends_with(" will appear naked."))
        {
            empty.extend(id_and_name(who));
        } else if line.ends_with(" that can't be worn by given actor.") {
            refused.extend(person.clone());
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
    // The next line may have fit them.
    refused.retain(|id, _| !dressed.contains_key(id) && !empty.contains_key(id));
    played.refused = some_of(refused.into_values(), MANY);
    let mut by_file: BTreeMap<_, Vec<String>> = BTreeMap::new();
    for (id, name) in empty {
        let file = dressed.get(&id).filter(|place| !is_ours(place));
        by_file.entry(file.cloned()).or_default().push(name);
    }
    let naked = by_file.into_iter().map(|(file, names)| Naked {
        file,
        names: some_of(names.into_iter(), MANY),
    });
    played.naked = naked.filter(|one| !one.names.is_empty()).collect();
    let mut near: Vec<_> = near.into_iter().map(|(name, at)| (at, name)).collect();
    near.sort_by(|a, b| b.cmp(a));
    played.near = some_of(near.into_iter().map(|(_, name)| name), MANY);
    let mut last: Vec<_> = people.into_values().collect();
    last.sort_by(|a, b| b.cmp(a));
    played.such_as = some_of(last.into_iter().map(|(_, name)| name), SOME);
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
    Some((
        id,
        name.map_or(String::new(), |(name, _)| name.trim().to_owned()),
    ))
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
                "\"Hulda \" [ACHR:0001A67C] (Base: Hulda \"Hulda\" [NPC_:00013BA3])",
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
        let near = json!(["Hulda", "Carlotta", "Ysolda", "Guard: Riften", "Belethor"]);
        let expected =
            json!({"people": 7, "such_as": names, "near": near, "problems": [], "notes": []});
        assert_eq!(of(&log), expected);
        let first = START.len() + 4 * 4;
        let nobody = of(&[&START[..], &log[first..first + 4]].concat());
        assert_eq!(
            nobody["notes"],
            json!(["Nobody with new clothes came near"])
        );
    }

    #[test]
    fn it_says_who_was_left_naked() {
        let who = |name: &str, id: u32| {
            format!("\"{name}\" [ACHR:{id:08X}] (Base: {name} \"{name}\" [NPC_:00013BA3])")
        };
        let came = |name, id| format!("[📦] Distribution for {}", who(name, id));
        let set = |file| format!("[📦] \t\tEmptySet \"\" [OTFT:FE000801] @ {file}");
        let naked = |name, id| {
            let who = who(name, id);
            format!("[🧥] \t⚠️ Outfit EmptySet [OTFT:FE000801] is empty - {who} will appear naked.")
        };
        let refused =
            "[🧥] \tAttempted to set Outfit Set [OTFT:FE000801] that can't be worn by given actor.";
        let lines = [
            came("Hulda", 1),
            set("Some Mod_DISTR.ini"),
            // An item from another file says nothing about the outfit.
            "[📦] \t\tGold \"Gold\" [MISC:0000000F] @ Gifts_DISTR.ini".into(),
            naked("Hulda", 1),
            naked("Hulda", 1),
            came("Belethor", 2),
            set("Some Mod_DISTR.ini"),
            naked("Belethor", 2),
            // Somebody undressed this one in the game.
            naked("Carlotta", 3),
            came("Ri'saad", 4),
            refused.into(),
            // The next one fits.
            came("Ysolda", 5),
            refused.into(),
            set("~Atrium clothing_DISTR.ini"),
        ];
        let lines: Vec<_> = START
            .into_iter()
            .chain(lines.iter().map(String::as_str))
            .collect();
        let played = of(&lines);
        assert_eq!(
            played["naked"],
            json!([
                {"names": ["Carlotta"]},
                {"file": "Some Mod_DISTR.ini", "names": ["Hulda", "Belethor"]},
            ])
        );
        assert_eq!(played["refused"], json!(["Ri'saad"]));
        assert_eq!(
            (&played["people"], &played["such_as"]),
            (&json!(1), &json!(["Ysolda"]))
        );
        let nobody = of(&START);
        for part in ["naked", "refused", "near"] {
            assert_eq!(nobody.get(part), None);
        }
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
