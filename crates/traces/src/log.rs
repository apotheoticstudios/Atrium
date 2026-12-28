//! Groups the entries of a log: what it says, how often, from when to when, and one example.
//!
//! - Reads Papyrus logs and those of SKSE plugins, ReShade, LOOT, xEdit, DynDOLOD, TexGen, Pandora,
//!   Nemesis, BodySlide, PGPatcher and others. The lines themselves show their form.
//! - Goes through the log once and only keeps the groups, so that its size does not matter.
//! - An entry can have several lines, such as the stack below an error in a script. A line without
//!   a time belongs to the entry above it, unless the log has no times at all.
#[cfg(test)]
mod tests;

use crate::text::{self, decode, kept, patterns, some, Level, Time, LONGEST_LINE};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    io::{self, BufRead, BufReader, Read, Seek, SeekFrom},
};

const MOST_GROUPS: usize = 5000;
/// Groups that are only information. A mod that writes something new each time must not take the
/// room of the errors.
const MOST_INFOS: usize = 1000;
/// Bytes of the text that makes a group.
const LONGEST_TEXT: usize = 500;
/// Bytes and lines of an example.
const LONGEST_SAMPLE: usize = 4000;
const MOST_LINES: usize = 40;
/// Bytes that recognise a log.
const MARK: u64 = 256;

patterns! {
    // In front of the text: `C:\src\main.cpp(12): `, `(main.cpp:12) ` and `(main.cpp): `.
    SOURCE = r#"^(?:[^\[\]|"]{1,300}?\.(?:cpp|cc|cxx|ixx|h|hpp|rs)\(\d+\): |\([^\s():]+\.(?:cpp|cc|cxx|ixx|h|hpp|rs)(?::\d+)?\):? *)"#;
    // In brackets: `File.cpp:12` and `file.cpp      :12  `.
    SOURCE_WORD = r"^[^\s:]+\.\w{1,4}\s*:\s*\d+\s*$";
    // Where no level is written. The last ones are Papyrus' own words.
    INSIDE = r"(?i)(<\s?error\b|\b(?:error|fatal|critical)\s?:|exception\s?:|unhandled exception|critical failure|<unresolved)|<\s?warning\b|\bwarning\s?:|^cannot open store for class|^suspended stack count|^replacing native function";
    // Papyrus names scripts in many ways. "The script object" is none of them.
    SCRIPT = r#"(?i)(?:^script|\bon script|\bbind script|\bfor class|\bfound on object|\blinked type|\bunable to link) "?(\w+)"#;
    FORM_ID = r"(?:0x|[(\[:])([0-9A-Fa-f]{8})\b";
    // In quotes or brackets, where it can have spaces, or a path, or a word. The first quote must
    // not be the one in "can't".
    FILE = r#"(?i)(?:["`\[<(]|\B')([^"'`\[\]<>()\t]+\.(?:es[pml]|bsa|dll|exe|nif|dds|hkx|pex|psc|seq|swf|ini|json|toml|yaml|xml|txt))["'`\]>)]|(\b[a-z]:[\\/][^"<>|*?\t]*?\.\w{2,4})\b|([^\s"'`<>|*?()\[\]]+\.(?:es[pml]|bsa|dll|exe|nif|dds|hkx|pex|psc|seq|swf|ini|json|toml|yaml|xml|txt))\b"#;
}

#[derive(Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Log {
    /// In the order in which they first appear.
    pub groups: Vec<Group>,
    pub entries: u64,
    /// Entries that belong to no group, because there were too many different ones.
    pub left_out: u64,
}

#[derive(Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Group {
    /// The same for the same problem in another run: the text and the place in the script, in
    /// lower case. Papyrus writes a name now in this and now in that case.
    pub key: String,
    /// The first line without time and level. `#` stands for all numbers and IDs.
    pub text: String,
    /// The highest one of its entries.
    pub level: Level,
    pub count: u64,
    /// Local time as `2026-12-27 15:04:05`, or `15:04:05` if the log has no dates. None if it has
    /// no times. Of a line without a time, it is the last one above.
    pub first: Option<String>,
    pub last: Option<String>,
    /// The first entry as the log has it, with all of its lines.
    pub sample: String,
    /// Where it happened in a Papyrus log, or else the script that the text names.
    pub script: Option<String>,
    /// Eight hexadecimal digits.
    pub form_id: Option<String>,
    /// The first file that the text names. Without quotes around it, a name with spaces is cut.
    pub file: Option<String>,
    /// Papyrus writes it in every session, or it is left over in the save from an older version
    /// of a mod.
    pub harmless: bool,
}

/// How far a log went at some moment. Kept from before a run, it leads to what the run added.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Position {
    pub end: u64,
    /// From some of the text up to there, to see whether the log was replaced since.
    pub mark: u32,
}
impl Position {
    /// The end of the log as it is now.
    pub fn of(log: &mut (impl Read + Seek)) -> io::Result<Self> {
        let end = log.seek(SeekFrom::End(0))?;
        let mark = mark(log, end)?;
        Ok(Self { end, mark })
    }
}
fn mark(log: &mut (impl Read + Seek), end: u64) -> io::Result<u32> {
    let mut text = Vec::new();
    for from in [0, end.saturating_sub(MARK)] {
        log.seek(SeekFrom::Start(from))?;
        log.by_ref()
            .take(MARK.min(end - from))
            .read_to_end(&mut text)?;
    }
    // FNV-1a. The hashes of the standard library can change with its version.
    let hash = text.iter().fold(0x811C_9DC5, |hash: u32, byte| {
        (hash ^ u32::from(*byte)).wrapping_mul(0x0100_0193)
    });
    Ok(hash)
}

/// Reads a log from a position on, or all of it. Many programs replace their log at every start.
/// It is then read from its start, too, whatever the position says.
pub fn read(log: &mut (impl Read + Seek), from: Option<&Position>) -> io::Result<Log> {
    let size = log.seek(SeekFrom::End(0))?;
    let mut start = 0;
    let mut replaced = false;
    if let Some(from) = from {
        if from.end <= size && mark(log, from.end)? == from.mark {
            start = from.end;
        } else {
            replaced = true;
        }
    }
    log.seek(SeekFrom::Start(start))?;
    // Not further, even if the program goes on writing.
    let mut lines = BufReader::with_capacity(1 << 18, log.by_ref().take(size - start));
    let mut reader = Reader::default();
    let mut line = Vec::new();
    while next(&mut lines, &mut line)? {
        let line = decode(&line);
        // Some files start with a sign that they are UTF-8.
        let line = line.trim_start_matches('\u{FEFF}');
        // BodySlide keeps its last runs when it shortens its log.
        if replaced && is_new_session(line) {
            reader = Reader::default();
        }
        reader.line(line);
    }
    Ok(reader.finish())
}
/// Reads a line, but not all of one that never ends.
fn next(log: &mut impl BufRead, line: &mut Vec<u8>) -> io::Result<bool> {
    line.clear();
    // One byte more tells `decode` that the line goes on.
    let most = LONGEST_LINE as u64 + 1;
    let read = log.by_ref().take(most).read_until(b'\n', line)?;
    if read as u64 == most && !line.ends_with(b"\n") {
        log.skip_until(b'\n')?;
    }
    Ok(read > 0)
}
/// BodySlide, and xEdit with everything that is made of it.
fn is_new_session(line: &str) -> bool {
    line.starts_with("[#Log ") || line.contains(" starting session ")
}

#[derive(Default)]
struct Reader {
    log: Log,
    known: HashMap<String, usize>,
    infos: usize,
    /// The first and the last time of each group.
    times: Vec<[Option<Time>; 2]>,
    entry: Option<Entry>,
    now: Option<Time>,
    /// Whether the log has times at all.
    timed: bool,
}
#[derive(Default)]
struct Entry {
    papyrus: bool,
    level: Level,
    /// Of the first line, without time and level.
    text: String,
    sample: String,
    lines: usize,
    /// The script and its function, and whether only the game's own part of it is known.
    place: Option<(String, bool)>,
}
impl Reader {
    fn line(&mut self, line: &str) {
        if line.is_empty() {
            return;
        }
        let start = start(line);
        let indented = line.starts_with([' ', '\t']);
        // With times, an indented line with a level only explains the one above.
        let new = start.timed || start.level.is_some() && !(indented && self.timed);
        if let Some(entry) = self
            .entry
            .as_mut()
            .filter(|_| !new && (self.timed || indented))
        {
            entry.add(line);
            return;
        }
        self.group();
        self.timed |= start.timed;
        self.now = start.time.or(self.now);
        self.entry = Some(Entry {
            // `[12/27/2026 - 03:04:05PM] text`. Only Papyrus writes that.
            papyrus: start.timed && matches!(line.as_bytes().get(22..25), Some(b"AM]" | b"PM]")),
            level: start.level.unwrap_or_else(|| inside(start.text)),
            text: shortened(start.text, LONGEST_TEXT).to_owned(),
            sample: shortened(line, LONGEST_SAMPLE).to_owned(),
            lines: 1,
            place: None,
        });
    }

    /// Adds the entry that just ended to its group.
    fn group(&mut self) {
        let Some(entry) = self.entry.take() else {
            return;
        };
        self.log.entries += 1;
        let text = normal(&entry.text);
        let mut key = text.to_ascii_lowercase();
        if let Some((place, _)) = &entry.place {
            key.push_str(" @ ");
            key.push_str(&place.to_ascii_lowercase());
        }
        if let Some(&at) = self.known.get(&key) {
            let group = &mut self.log.groups[at];
            group.count += 1;
            group.level = group.level.max(entry.level);
            self.times[at][1] = self.now;
            return;
        }
        let info = entry.level == Level::Info;
        if self.log.groups.len() == MOST_GROUPS || info && self.infos == MOST_INFOS {
            self.log.left_out += 1;
            return;
        }
        self.infos += usize::from(info);
        self.known.insert(key.clone(), self.log.groups.len());
        self.times.push([self.now; 2]);
        self.log.groups.push(entry.into_group(key, text));
    }

    fn finish(mut self) -> Log {
        self.group();
        for (group, [first, last]) in self.log.groups.iter_mut().zip(self.times) {
            group.first = first.map(|time| time.to_string());
            group.last = last.map(|time| time.to_string());
        }
        self.log
    }
}
impl Entry {
    /// Adds a line that belongs to it.
    fn add(&mut self, line: &str) {
        if let Some((place, native)) = place(line) {
            // The game's own functions only do what the script below them asks for.
            if self.place.as_ref().is_none_or(|(_, native)| *native) {
                self.place = Some((place.to_owned(), native));
            }
        } else if self.level < Level::Error {
            self.level = self.level.max(inside(line));
        }
        if self.lines == MOST_LINES || self.sample.len() + line.len() > LONGEST_SAMPLE {
            if self.lines <= MOST_LINES {
                self.sample.push_str("\n…");
            }
            self.lines = MOST_LINES + 1;
        }
        if self.lines < MOST_LINES {
            self.lines += 1;
            self.sample.push('\n');
            self.sample.push_str(line);
        }
    }

    fn into_group(self, key: String, text: String) -> Group {
        let script = match &self.place {
            Some((place, _)) => place.split('.').next(),
            None if self.papyrus => SCRIPT
                .captures(&self.text)
                .and_then(|script| script.get(1).map(|script| script.as_str())),
            None => None,
        };
        let id = |text: &str| {
            let mut ids = FORM_ID
                .captures_iter(text)
                .map(|id| id[1].to_ascii_uppercase());
            ids.find(|id| id != "00000000")
        };
        let file = FILE.captures(&self.text);
        let file = file.and_then(|file| file.iter().skip(1).flatten().next().map(|f| f.as_str()));
        Group {
            key,
            text,
            level: self.level,
            count: 1,
            first: None,
            last: None,
            script: script.and_then(some),
            // The object on which the script ran is only named by the stack.
            form_id: id(&self.text).or_else(|| id(&self.sample)),
            file: file.map(kept),
            harmless: self.papyrus && is_harmless(&self.text),
            sample: self.sample,
        }
    }
}

struct Start<'a> {
    /// Whether the line has a time of its own.
    timed: bool,
    time: Option<Time>,
    level: Option<Level>,
    text: &'a str,
}
/// Takes time and level off the start of a line.
fn start(line: &str) -> Start<'_> {
    if let Some((time, rest)) = text::time(line) {
        let (level, text) = level(rest);
        return Start {
            timed: true,
            time: Some(time),
            level,
            text,
        };
    }
    // xEdit counts minutes and seconds since it started.
    let elapsed = matches!(
        line.as_bytes(),
        [
            b'[',
            b'0'..=b'9',
            b'0'..=b'9',
            b':',
            b'0'..=b'9',
            b'0'..=b'9',
            b']',
            ..
        ]
    );
    let (level, text) = level(if elapsed { &line[7..] } else { line });
    Start {
        timed: elapsed,
        time: None,
        level,
        text,
    }
}

/// Finds the level in front of a text. What programs write there besides, such as the number of
/// the thread, their own name and the place in their source, says nothing about the problem.
fn level(text: &str) -> (Option<Level>, &str) {
    let text = text.trim_start();
    // wxWidgets, and so BodySlide, numbers its levels.
    if let [b'[', digit @ b'0'..=b'9', b']', b'\t', ..] = text.as_bytes() {
        let level = match digit {
            b'0' | b'1' => Level::Error,
            b'2' => Level::Warning,
            _ => Level::Info,
        };
        return (Some(level), after_source(&text[4..]));
    }
    let mut found = None;
    let mut text = after_source(text);
    let mut rest = text;
    let mut named = false;
    for _ in 0..6 {
        let Some((word, after)) = bracket(rest) else {
            break;
        };
        let level = Level::named(word).filter(|_| found.is_none());
        let useless = word.bytes().all(|b| b.is_ascii_digit()) || SOURCE_WORD.is_match(word);
        if level.is_some() || useless && !named {
            text = after;
        }
        found = found.or(level);
        // A name behind the level belongs to the text.
        named = level.is_none() && (named || !useless);
        rest = after;
    }
    if found.is_none() {
        let end = text.find(|c: char| !c.is_ascii_alphabetic());
        let (word, after) = text.split_at(end.unwrap_or(text.len()));
        let after = after.trim_start().strip_prefix(':');
        // "Critical hit" is a part of the game.
        let sure = after.is_some() || !word.eq_ignore_ascii_case("critical");
        found = Level::named(word).filter(|_| word.len() > 1 && sure);
        text = after
            .filter(|_| found.is_some())
            .map_or(text, str::trim_start);
    }
    (found, after_source(text))
}
fn after_source(text: &str) -> &str {
    SOURCE
        .find(text)
        .map_or(text, |source| &text[source.end()..])
}
/// Splits `[word] text`, `[word]: text` and `| word | text`.
fn bracket(text: &str) -> Option<(&str, &str)> {
    let (word, rest) = match text.strip_prefix('[') {
        Some(text) => text.split_once(']')?,
        None => text.strip_prefix('|')?.split_once('|')?,
    };
    Some((word.trim(), rest.trim_start_matches([' ', ':'])))
}
/// The level of a text that has none in front.
fn inside(text: &str) -> Level {
    match INSIDE.captures(text) {
        Some(found) if found.get(1).is_some() => Level::Error,
        Some(_) => Level::Warning,
        None => Level::Info,
    }
}

/// Reads the place in `[Quest (FE012800)].SomeScript.OnInit() - "SomeScript.psc" Line 12`, and
/// whether it is one of the game's own functions.
fn place(line: &str) -> Option<(&str, bool)> {
    let (call, rest) = line.split_once("() - \"")?;
    let mut dots = call.rmatch_indices('.').map(|(at, _)| at);
    dots.next()?;
    let object = dots.next()?;
    Some((&call[object + 1..], rest.starts_with("<native>")))
}

/// What Papyrus writes in every session.
const EVERY_SESSION: [&str; 9] = [
    "Papyrus log opened",
    "Update budget:",
    "Memory page:",
    "VM is freezing",
    "VM is frozen",
    "VM is thawing",
    "Reverting game",
    "Loading game",
    "Saving game",
];
/// Left over in a save after an update of a mod. The game skips it.
const LEFT_OVER: [&str; 2] = [
    "because the script no longer contains that property",
    "This variable will be skipped",
];
fn is_harmless(text: &str) -> bool {
    EVERY_SESSION.iter().any(|start| text.starts_with(start))
        || LEFT_OVER.iter().any(|words| text.contains(words))
}

/// Writes `#` for everything that changes each time: numbers, IDs, addresses and the numbers of
/// variables that Papyrus makes itself, such as `::temp12`.
fn normal(text: &str) -> String {
    const UNITS: [&str; 9] = ["ms", "s", "us", "ns", "KB", "MB", "GB", "x", "th"];
    let digit = |c: char| c.is_ascii_digit();
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(first) = rest.chars().next() {
        let end = rest.find(|c: char| !c.is_alphanumeric() && c != '_');
        let (word, after) = rest.split_at(end.unwrap_or(rest.len()).max(first.len_utf8()));
        rest = after;
        let unit = word.trim_start_matches(digit);
        let hex = |word: &str| word.bytes().all(|b| b.is_ascii_hexdigit());
        if unit.len() < word.len() && (unit.is_empty() || UNITS.contains(&unit)) {
            // `-12.5` and `1.6.1170` are one number, `2026-12-27` is not.
            let joined = |c: char| c.is_alphanumeric() || c == '#';
            if out.ends_with('-') && !out[..out.len() - 1].ends_with(joined) {
                out.pop();
            }
            while let Some(more) = rest
                .strip_prefix(['.', ','])
                .filter(|r| r.starts_with(digit))
            {
                rest = more.trim_start_matches(digit);
            }
            out.push('#');
            out.push_str(unit);
        } else if word.strip_prefix("0x").is_some_and(hex)
            || word.len() >= 6 && word.contains(digit) && hex(word)
            // The parts in the middle of `6f1b2c3d-abcd-4e5f-beef-0123456789ab`.
            || word.len() == 4 && hex(word) && out.ends_with("#-") && rest.starts_with('-')
        {
            out.push('#');
        } else if word.starts_with("temp") && out.ends_with("::") {
            out.push_str(word.trim_end_matches(digit));
            out.push('#');
        } else {
            out.push_str(word);
        }
    }
    out
}

/// The start of a text, with no letter cut in two.
fn shortened(text: &str, most: usize) -> &str {
    &text[..text.floor_char_boundary(most)]
}
