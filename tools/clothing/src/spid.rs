//! The files of SPID: reading those of others as SPID does, and writing ours.
use crate::person::{Fits, Person, all, any, same, without};
use atrium_plugins::{Data, Game, Id, Plugin};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::{fs, io};

/// SPID takes the first line that fits, in the order of the file names. So the rules of others
/// win over the ones in `LAST`, and lose against those in `FIRST`.
pub const FIRST: &str = "!Atrium clothing_DISTR.ini";
pub const LAST: &str = "~Atrium clothing_DISTR.ini";

#[derive(Debug)]
pub struct Filter<T> {
    all: Vec<T>,
    not: Vec<T>,
    /// A part of a name is enough.
    like: Vec<T>,
    one: Vec<T>,
}

impl<T> Filter<T> {
    fn map<U>(self, change: impl Fn(T) -> U) -> Filter<U> {
        let each = |list: Vec<T>| list.into_iter().map(&change).collect();
        Filter {
            all: each(self.all),
            not: each(self.not),
            like: each(self.like),
            one: each(self.one),
        }
    }

    fn fits(&self, test: impl Fn(&T) -> Fits, like: impl Fn(&T) -> Fits) -> Fits {
        fn one<T>(list: &[T], test: impl Fn(&T) -> Fits) -> Fits {
            if list.is_empty() {
                Some(true)
            } else {
                any(list.iter().map(test))
            }
        }
        let parts: [&dyn Fn() -> Fits; 4] = [
            &|| one(&self.one, &test),
            &|| one(&self.like, &like),
            &|| all(self.all.iter().map(&test)),
            &|| any(self.not.iter().map(&test)).map(|fits| !fits),
        ];
        all(parts.iter().map(|part| part()))
    }
}

/// What a name in the filter for forms means.
#[derive(Debug)]
enum Form {
    /// And what it means if a person does not have it.
    Id(Id, Fits),
    /// An active plugin.
    Plugin(String),
    /// It is not there, or its mod is not. SPID skips it.
    Missing,
}

/// What SPID finds by a name or an ID.
pub fn find(game: &Game, text: &str) -> Option<Id> {
    let old = is_old_id(text).then(|| format!("0x{text}"));
    let id = game.find(old.as_deref().unwrap_or(text))?;
    let (digits, plugin) = text.split_once('~').unwrap_or_default();
    // It adds the number to the first ID of the plugin, also if that is another plugin then.
    let is_other = game.plugin(plugin.trim()).is_some_and(|plugin| {
        let digits = digits.trim().trim_start_matches("0x");
        u32::from_str_radix(digits, 16).is_ok_and(|number| number > largest(plugin))
    });
    (!is_other).then_some(id)
}

/// The largest ID that a plugin has room for.
pub fn largest(plugin: &Plugin) -> u32 {
    if plugin.light { 0xFFF } else { 0xFF_FFFF }
}

fn form(game: &Game, text: &str) -> Form {
    if !text.contains('~') && text.contains(".es") {
        let plugin = game.plugin(text);
        return plugin.map_or(Form::Missing, |plugin| Form::Plugin(plugin.name.clone()));
    }
    match find(game, text) {
        Some(id) => Form::Id(id, without(game, id)),
        // shortcut: it can be the name of one actor in the world, which nobody here reads.
        None => Form::Missing,
    }
}

/// What a rule can give, and what SPID calls it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum What {
    Outfit,
    /// An outfit for the night.
    Sleep,
    /// A single thing.
    Piece,
}

impl What {
    fn word(self) -> &'static str {
        match self {
            Self::Outfit => "Outfit",
            Self::Sleep => "SleepOutfit",
            Self::Piece => "Item",
        }
    }
}

#[derive(Debug)]
struct Name {
    text: String,
    /// If a part of a name is enough: the keywords of SPID with this part.
    keywords: Vec<String>,
}

/// A rule for clothes, weapons or a keyword.
#[derive(Debug)]
pub struct Line {
    pub place: String,
    pub gives: Option<(What, Id)>,
    /// It is for clothes that are not there. The plugin with them, if the line says which one.
    pub lacks: Option<String>,
    /// The keyword that it gives, in lower case.
    keyword: Option<String>,
    /// In lower case.
    strings: Filter<Name>,
    /// Those of these names that are keywords of SPID.
    asks_for: Vec<String>,
    forms: Filter<Form>,
    /// Needs a level or a skill.
    levels: bool,
    traits: Vec<String>,
    /// Of 100. The game rolls for each line and each NPC.
    chance: f32,
}

/// The words between two bars. "NONE" is the same as nothing.
fn parts(text: &str, sign: char) -> Vec<&str> {
    let text = text.trim();
    if text.is_empty() || same(text, "none") {
        return Vec::new();
    }
    text.split(sign).map(str::trim).collect()
}

/// `None` if there is an empty word. SPID refuses the whole line then.
pub fn filter(text: &str, like: bool) -> Option<Filter<String>> {
    let mut filter = Filter {
        all: Vec::new(),
        not: Vec::new(),
        like: Vec::new(),
        one: Vec::new(),
    };
    for part in parts(text, ',') {
        if part.is_empty() {
            return None;
        }
        if part.contains('+') {
            let parts = parts(part, '+').into_iter().map(String::from);
            filter.all.extend(parts);
        } else if let Some(part) = part.strip_prefix('-') {
            filter.not.push(part.into());
        } else if let Some(part) = part.strip_prefix('*').filter(|_| like) {
            filter.like.push(part.into());
        } else {
            filter.one.push(part.into());
        }
    }
    Some(filter)
}

/// `None` if this is a rule for something else, or a comment, or SPID would refuse it.
fn line(game: &Game, place: String, text: &str) -> Option<Line> {
    let (kind, value) = text.split_once('=')?;
    let kind = kind.trim();
    let kind = kind.strip_prefix("Final").unwrap_or(kind);
    let what = match kind {
        "Outfit" => Some(What::Outfit),
        "SleepOutfit" => Some(What::Sleep),
        "Item" => Some(What::Piece),
        "Form" | "Keyword" => None,
        _ => return None,
    };
    let mut value = value.trim().to_string();
    if !value.contains('~') {
        value = value.replacen(" - ", "~", 1);
    }
    let mut fields: Vec<_> = value.split('|').map(str::trim).collect();
    if fields[0].is_empty() || fields.len() > 7 {
        return None;
    }
    fields.resize(7, "");
    let given = find(game, fields[0]).filter(|_| kind != "Keyword");
    let given = given.and_then(|id| match (game.outfit(id), what) {
        (Some(_), None) => Some((What::Outfit, id)),
        (Some(_), Some(What::Outfit | What::Sleep)) => Some((what?, id)),
        (None, None | Some(What::Piece)) => Some((What::Piece, id)),
        _ => None,
    });
    let lacks = given.is_none() && [Some(What::Outfit), Some(What::Sleep)].contains(&what);
    let lacks = lacks.then(|| {
        let plugin = fields[0].split_once('~').map_or("", |(_, plugin)| plugin);
        let is_gone = !plugin.is_empty() && game.plugin(plugin.trim()).is_none();
        if is_gone {
            plugin.trim().into()
        } else {
            String::new()
        }
    });
    let digits = |text: &&str| {
        let text = text.trim_end_matches(|c: char| !c.is_ascii_digit());
        text.parse()
    };
    let chance: f32 = parts(fields[6], '!')
        .first()
        .map_or(Ok(100.0), digits)
        .ok()?;
    Some(Line {
        place,
        gives: given,
        lacks,
        keyword: (kind == "Keyword").then(|| fields[0].to_lowercase()),
        strings: filter(fields[1], true)?.map(|text| Name {
            text: text.to_lowercase(),
            keywords: Vec::new(),
        }),
        forms: filter(fields[2], false)?.map(|text| form(game, &text)),
        asks_for: Vec::new(),
        levels: !parts(fields[3], ',').is_empty(),
        traits: parts(fields[4], '/')
            .into_iter()
            .map(String::from)
            .collect(),
        chance,
    })
}

pub fn lines(game: &Game, file: &str, text: &str) -> Vec<Line> {
    let numbered = text.trim_start_matches('\u{feff}').lines().zip(1..);
    // SPID only reads what stands before the first heading.
    let numbered = numbered.take_while(|(text, _)| !text.trim_start().starts_with('['));

    let read = |(text, number)| line(game, format!("{file}, line {number}"), text);
    numbered.filter_map(read).collect()
}

/// The rules of all mods, in the order in which SPID tries them. Ours only if `ours` is set.
pub fn read(game: &Game, data: &Data, ours: bool) -> io::Result<Vec<Line>> {
    let mut files = Vec::new();
    for (name, path) in data.files("")? {
        // Upper and lower case count here, for SPID too.
        let is_ours = [FIRST, LAST].contains(&&*name);
        if name.contains("_DISTR") && name.ends_with(".ini") && (ours || !is_ours) {
            files.push((name, path));
        }
    }
    files.sort();
    let mut all = Vec::new();
    for (name, path) in files {
        let text = fs::read(path)?;
        all.extend(lines(game, &name, &String::from_utf8_lossy(&text)));
    }
    let keywords: BTreeSet<_> = all.iter().filter_map(|line| line.keyword.clone()).collect();
    for line in &mut all {
        let names = &mut line.strings;
        for part in &mut names.like {
            let with = keywords.iter().filter(|name| name.contains(&part.text));
            part.keywords = with.cloned().collect();
            line.asks_for.extend(part.keywords.iter().cloned());
        }
        let exact = names.all.iter().chain(&names.not).chain(&names.one);
        let exact = exact.filter(|name| keywords.contains(&name.text));
        line.asks_for.extend(exact.map(|name| name.text.clone()));
    }
    Ok(all)
}

impl Line {
    /// If the person gets what this line gives. If only the dice decide, also its chance.
    pub fn fits(&self, game: &Game, person: &Person) -> (Fits, Option<f32>) {
        if self.chance <= 0.0 {
            return (Some(false), None);
        }
        match self.is_for(game, person) {
            Some(true) if self.chance < 100.0 => (None, Some(self.chance)),
            fits => (fits, None),
        }
    }

    fn is_for(&self, game: &Game, person: &Person) -> Fits {
        let opposite = |fits: Fits| fits.map(|fits| !fits);
        let called = |name: &Name| person.is_called(&name.text);
        let like = |part: &Name| {
            let keywords = part.keywords.iter();
            let given = any(keywords.map(|name| person.is_called(name)));
            any([given, person.is_called_like(&part.text)])
        };
        let form = |form: &Form| match form {
            Form::Id(id, unless) => person.has(*id, *unless),
            Form::Plugin(name) => Some(person.is_from(game, name)),
            Form::Missing => Some(false),
        };
        // It skips them, but refuses the line if it has to skip all of them.
        let not = &self.forms.not;
        let refused = !not.is_empty() && not.iter().all(|form| matches!(form, Form::Missing));
        let traits = self.traits.iter().map(|text| match text.as_str() {
            "F" | "-M" => person.is_female(),
            "M" | "-F" => opposite(person.is_female()),
            "U" => person.is_unique(),
            "-U" => opposite(person.is_unique()),
            "C" => Some(false),
            // Somebody else only is one if the player made it so.
            "T" => person.is_teammate(),
            "-T" => opposite(person.is_teammate()),
            "S" | "-S" | "L" | "-L" | "D" => None,
            _ => Some(true),
        });
        // One after the other, because most lines fail at the first.
        let parts: [&dyn Fn() -> Fits; 5] = [
            &|| Some(!refused),
            &|| self.forms.fits(form, form),
            &|| self.strings.fits(called, like),
            &|| if self.levels { None } else { Some(true) },
            &|| all(traits.clone()),
        ];
        all(parts.iter().map(|part| part()))
    }
}

/// Gives the person the keywords that SPID would give. Outfits often depend on them.
pub fn give_keywords(lines: &[Line], game: &Game, person: &mut Person) {
    let lines = lines
        .iter()
        .filter_map(|line| Some((line, line.keyword.as_ref()?)));
    let lines: Vec<_> = lines.collect();
    // One keyword can need another one that comes later in the files.
    // shortcut: a line that needs a keyword to be absent may be judged too early. SPID sorts them.
    let mut last: Option<Vec<&str>> = None;
    for _ in 0..lines.len() {
        let mut new: Vec<&str> = Vec::new();
        for (line, keyword) in &lines {
            // The others would say the same as before.
            let is_new = |name: &String| last.iter().flatten().any(|new| new == name);
            let before = person.is_called(keyword);
            let again = last.is_none() || line.asks_for.iter().any(is_new);
            if before == Some(true) || !again {
                continue;
            }
            let now = any([before, line.fits(game, person).0]);
            if now != before {
                person.given.insert(keyword.to_string(), now);
                new.push(keyword);
            }
        }
        if new.is_empty() {
            break;
        }
        last = Some(new);
    }
}

/// "00012345", an old way to write an ID.
fn is_old_id(word: &str) -> bool {
    word.len() > 2 && word.starts_with("00") && word.chars().all(|c| c.is_ascii_hexdigit())
}

/// If SPID would read the name of this plugin as we write it.
pub fn can_name(plugin: &str) -> bool {
    // It makes "0x1" of the word "001", wherever that stands.
    let mut words = plugin.split(|c: char| !c.is_ascii_alphanumeric() && c != '_');
    plugin.is_ascii() && !plugin.contains(['+', ',', '~', '|']) && !words.any(is_old_id)
}

/// One line that gives something to exactly these NPCs. Never to children: they are kept out by
/// SPID's own filter, and by name if one of them is made from an NPC of this line. Its filter for
/// followers also knows those who only became one in the game. `rest` is how many of it, and how
/// likely that is.
pub fn write(
    game: &Game,
    what: What,
    thing: Id,
    npcs: &[Id],
    not: &[Id],
    followers: bool,
    rest: &str,
) -> String {
    let npcs = npcs.iter().map(|id| game.text_id(*id));
    let not = not.iter().map(|id| format!("-{}", game.text_id(*id)));
    let names: Vec<_> = npcs.chain(not).collect();
    let (what, thing) = (what.word(), game.text_id(thing));
    let traits = if followers { "-C" } else { "-C/-T" };
    format!(
        "{what} = {thing}|NONE|{}|NONE|{traits}{rest}\n",
        names.join(",")
    )
}

/// A line that gives an outfit to so many of 100 of those who are made from these NPCs. For the
/// others the next line counts. SPID goes by the text of the line, the player and the person, so it
/// is always the same ones as long as not one letter of it changes.
#[derive(Clone, Debug)]
pub struct Share {
    /// It is in the file that comes before those of others.
    pub first: bool,
    pub thing: Id,
    pub npcs: Vec<Id>,
    pub not: Vec<Id>,
    pub followers: bool,
}

impl Share {
    pub fn line(&self, game: &Game) -> String {
        const REST: &str = "|NONE|15!";
        let (npcs, not) = (&self.npcs, &self.not);
        write(
            game,
            What::Outfit,
            self.thing,
            npcs,
            not,
            self.followers,
            REST,
        )
    }
}

/// The lines of our own files that are such ones, and that would still be written the same way.
pub fn shares(game: &Game, data: &Data) -> io::Result<Vec<Share>> {
    let files = data.files("")?;
    let mut all = Vec::new();
    for (name, path) in files {
        if ![FIRST, LAST].contains(&&*name) {
            continue;
        }
        let text = fs::read(path)?;
        for text in String::from_utf8_lossy(&text).lines() {
            let Some(line) = line(game, String::new(), text) else {
                continue;
            };
            let ids = |forms: &[Form]| -> Vec<Id> {
                let ids = forms.iter().filter_map(|form| match form {
                    Form::Id(id, _) => Some(*id),
                    _ => None,
                });
                ids.collect()
            };
            let share = line.gives.map(|(_, thing)| Share {
                first: name == FIRST,
                thing,
                npcs: ids(&line.forms.one),
                not: ids(&line.forms.not),
                followers: line.traits.len() == 1,
            });
            all.extend(share.filter(|share| share.line(game).trim_end() == text));
        }
    }
    Ok(all)
}

/// Whom these new files give something else than those of ours that are in Data now, and which
/// outfit they had from them. `None` if there are none.
pub fn changes(
    game: &Game,
    data: &Data,
    now: [&str; 2],
) -> io::Result<Option<BTreeMap<String, Option<Id>>>> {
    let mut old = Vec::new();
    for path in [FIRST, LAST].iter().filter_map(|name| data.find(name)) {
        old.push(String::from_utf8_lossy(&fs::read(path)?).into_owned());
    }
    if old.is_empty() {
        return Ok(None);
    }
    let old = given([&old[0], old.get(1).map_or("", |text| text)]);
    let now = given(now);
    let all: BTreeSet<_> = old.keys().chain(now.keys()).collect();
    // Another outfit of the same pieces looks the same.
    let looks = |all: Option<&BTreeSet<(_, _, &str)>>| -> BTreeSet<_> {
        let look = |(what, chance, thing): &(&str, &str, &str)| {
            let outfit = find(game, thing).and_then(|id| game.outfit(id));
            let mut items = outfit.map_or(Vec::new(), |outfit| outfit.items.clone());
            items.sort();
            let other = items.is_empty().then(|| thing.to_string());
            (what.to_string(), chance.to_string(), items, other)
        };
        all.into_iter().flatten().map(look).collect()
    };
    let all = all.into_iter().filter(|id| {
        let (old, now) = (old.get(*id), now.get(*id));
        old != now && looks(old) != looks(now)
    });
    let had = |id: &str| {
        let mut all = old.get(id)?.iter();
        let (.., thing) = all.find(|(what, chance, _)| *what == "Outfit" && chance.is_empty())?;
        find(game, thing).filter(|id| game.outfit(*id).is_some())
    };
    Ok(Some(all.map(|id| (id.to_string(), had(id))).collect()))
}

/// What our own lines give to each ID: what kind of thing, how likely, and which one.
fn given(texts: [&str; 2]) -> HashMap<&str, BTreeSet<(&str, &str, &str)>> {
    let mut all: HashMap<_, BTreeSet<_>> = HashMap::new();
    for line in texts.iter().flat_map(|text| text.lines()) {
        let Some((what, rest)) = line.split_once(" = ") else {
            continue;
        };
        let fields: Vec<_> = rest.split('|').collect();
        let one = (what, fields.get(6).copied().unwrap_or_default(), fields[0]);
        let ids = fields.get(2).into_iter().flat_map(|ids| ids.split(','));
        for id in ids.filter(|id| !id.starts_with('-')) {
            all.entry(id).or_default().insert(one);
        }
    }
    all
}

/// Reads a file of ours again, and says if one of its lines could reach somebody who is not
/// surely an adult. This does not trust the code that chose the NPCs.
pub fn reaches_children(game: &Game, text: &str) -> bool {
    let users = game.users();
    let left_out: HashSet<_> = game.left_out().map(|npc| npc.id).collect();
    let ids = |forms: &[Form]| -> Option<Vec<Id>> {
        let id = |form: &Form| match form {
            Form::Id(id, _) => Some(*id),
            _ => None,
        };
        forms.iter().map(id).collect()
    };
    let read = lines(game, LAST, text);
    // A line that could not be read was not looked at either.
    let all = text.lines().filter(|line| !line.starts_with(';'));
    all.count() != read.len()
        || read.iter().any(|line| {
            let filter = (ids(&line.forms.one), ids(&line.forms.not));
            let (Some(npcs), Some(not)) = filter else {
                return true;
            };
            let reached = |id: &Id| {
                let mut all = users.of(*id).chain([*id]);
                // A faction or a race would reach people that are not named here.
                !game.is_npc(*id) || all.any(|id| left_out.contains(&id) && !not.contains(&id))
            };
            let traits: Vec<_> = line.traits.iter().map(String::as_str).collect();
            let no_child = matches!(traits[..], ["-C"] | ["-C", "-T"]);
            npcs.is_empty() || !no_child || npcs.iter().any(reached)
        })
}

#[cfg(test)]
#[path = "../../plugins/tests/made_up/mod.rs"]
mod made_up;

#[cfg(test)]
mod tests {
    use super::*;
    use made_up::*;

    /// If the other code ever gets it wrong, this must still see it.
    #[test]
    fn sees_a_line_that_could_reach_a_child() {
        let world = Made::new(MASTER, &[])
            .race(0x800, "NordRace", false)
            .race(0x801, "SmallRace", true)
            .record("OTFT", 0x802, "Iron", &[])
            .record("FACT", 0x803, "Bandits", &[])
            .npc(0x900, "Bob", 0x800, &[])
            .npc(0x901, "Tim", 0x801, &[])
            .from(0x902, "Ann", 0x801, 0x900, 0)
            .npc(0x903, "Gus", 0x800, &[]);
        let folder = Folder::new("clothing-reaches");
        folder.plugins(&[("Skyrim.esm", world.bytes())]);
        let game = folder.game().unwrap();
        let reaches = |filter: &str| {
            let line = format!("Outfit = 0x802~Skyrim.esm|NONE|{filter}");
            reaches_children(&game, &line)
        };
        let [bob, tim, ann, gus] =
            [0x900, 0x901, 0x902, 0x903].map(|id| format!("0x{id:X}~Skyrim.esm"));
        assert!(!reaches(&format!("{gus}|NONE|-C")));
        assert!(!reaches(&format!("{gus}|NONE|-C/-T")));
        assert!(reaches(&format!("{gus}|NONE|-T")));
        assert!(reaches(&format!("{gus}|NONE|-C/T")));
        assert!(reaches(&format!("{bob}|NONE|-C/-T")));
        assert!(!reaches(&format!("{gus},{bob},-{ann}|NONE|-C")));
        assert!(reaches(&format!("{bob}|NONE|-C")));
        assert!(reaches(&format!("{gus},{bob}|NONE|-C")));
        assert!(reaches(&format!("{tim}|NONE|-C")));
        assert!(reaches(&format!("{gus}|NONE|NONE")));
        assert!(reaches("NONE|NONE|-C"));
        assert!(reaches(
            "0x803~Skyrim.esm,-0x901~Skyrim.esm,-0x902~Skyrim.esm|NONE|-C"
        ));
        assert!(reaches("Skyrim.esm|NONE|-C"));
        // What could not be read was not checked.
        let good = format!("Item = 0x802~Skyrim.esm|NONE|{gus}|NONE|-C\n");
        assert!(!reaches_children(&game, &format!("; Hello\n{good}")));
        assert!(reaches_children(&game, &good.replace("Item", "Spell")));
    }
}
