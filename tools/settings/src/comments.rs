//! What the explanation in a settings file says about a number: what each one means, as in
//! `0 - off, 1 - player only`, the smallest and the largest one, or that it is a key.
use crate::chords::{self, Form, from_windows, named, windows_of};
use crate::menus::Setting;
use crate::value::{Kind, Limits};
use serde_json::Value;

/// So long can a name be. All of the explanation is there too.
const LONG: usize = 60;
/// What to know about a key if the file does not say whose code it is.
const UNSURE: &str = "If this key does nothing in the game, its mod counts keys in another way.";

/// Whether a text counts keys as Windows does. `0x24 is Home` says so, and `199 = Home` that it does
/// as SKSE. Nothing if it says neither.
pub fn of_windows(text: &str) -> Option<bool> {
    let (mut windows, mut skse) = (0, 0);
    for line in text.lines() {
        let words = line.split(|c: char| !c.is_ascii_alphanumeric());
        let words: Vec<_> = words.filter(|word| !word.is_empty()).collect();
        let is_hex = words.iter().any(|word| code(word).is_some());
        let number = |word: &&str| code(word).or_else(|| word.parse().ok());
        let numbers: Vec<i64> = words.iter().filter_map(number).collect();
        // A single letter is mostly a word, so it only counts beside `0x41`.
        let is_key = |word: &&&str| match word.as_bytes() {
            [sign] => is_hex && sign.is_ascii_uppercase(),
            _ => true,
        };
        let keys = words.iter().filter(is_key).filter_map(|word| named(word));
        for key in keys {
            let own = windows_of(key).map(i64::from);
            windows += numbers.iter().filter(|n| own == Some(**n)).count();
            skse += numbers.iter().filter(|n| key == **n).count();
        }
    }
    if windows != skse {
        return Some(windows > skse);
    }
    let text = text.to_lowercase();
    let has = |some: &[&str]| some.iter().any(|one| text.contains(one));
    let of_windows = has(&[
        "virtual key",
        "virtual-key",
        "virtualkey",
        "vk_",
        "vk code",
        "windows key code",
    ]);
    (of_windows != has(&OF_SKSE)).then_some(of_windows)
}

/// The whole number, also of `0x1F`.
fn whole(value: &Value) -> Option<i64> {
    value.as_str().map_or(value.as_i64(), code)
}

/// The keys whose names a setting has, if its value still is as its file has it.
pub fn by_name(setting: &Setting, form: Form) -> Option<Value> {
    let text = match &setting.value {
        Value::String(text) => text.clone(),
        Value::Bool(on) => i32::from(*on).to_string(),
        value => value.to_string(),
    };
    let is_read = matches!(setting.kind, Kind::Key { form, .. } if form != Form::One);
    chords::by_name(&text, form).filter(|_| !is_read)
}

/// A key that was taken away is 0 in its file, and that could be anything. One key alone does not say
/// that others can be held with it. The file of the mod says what it is.
pub fn is_still_a_key(old: &mut Setting, brought: &Setting) {
    let Kind::Key {
        windows,
        form,
        combo,
    } = brought.kind
    else {
        return;
    };
    if let Some(keys) = by_name(old, form) {
        (old.kind, old.value, old.why) = (Kind::key(windows, form), keys, brought.why);
        return;
    }
    let is_read = matches!(old.kind, Kind::Key { .. });
    let key = match &old.value {
        Value::String(text) if text.is_empty() || text == "NONE" => Some(0),
        value => whole(value).and_then(|key| match key {
            -1 | 0 => Some(key),
            _ if !combo => None,
            _ if windows && !is_read => from_windows(key),
            _ => Some(key).filter(|key| (1..=281).contains(key)),
        }),
    };
    if let Some(key) = key {
        (old.kind, old.value, old.why) = (Kind::key(windows, form), key.into(), brought.why);
        old.help.clone_from(&brought.help);
    }
}

/// Makes more of a number or a text than its value says. `windows` is what the rest of the file says
/// about its keys, see [`of_windows`].
pub fn explain(setting: &mut Setting, windows: Option<bool>) {
    let Setting {
        id,
        help,
        value,
        kind,
        look,
        why,
        ..
    } = setting;
    let windows = of_windows(help).or(windows);
    // One key of a combination is a number too.
    let text = match value {
        Value::Number(number) if help.to_lowercase().contains("combination") => number.to_string(),
        _ => value.as_str().unwrap_or("+").to_owned(),
    };
    let of_windows = windows == Some(true);
    let is_named = has_name_of_key(id, help, text.contains('+')) || chords::is_press(&text);
    let keys = chords::read(&text, help, of_windows).filter(|_| is_named);
    if let Some((form, keys)) = keys {
        (*kind, *value) = (Kind::key(of_windows, form), keys);
        return;
    }
    let is_none = |code: &i64| *code >= 1000 && wants_big_number(help);
    if whole(value).filter(is_none).is_some() && has_name_of_key(id, help, false) {
        (*kind, *value) = (Kind::key(of_windows, Form::One), (-1).into());
        return;
    }
    if let Some(code) = whole(value) {
        if of_windows {
            if let Some(key) = from_windows(code).filter(|_| has_name_of_key(id, help, false)) {
                (*kind, *value) = (Kind::key(true, Form::One), key.into());
                return;
            }
        } else if is_key(id, help, code)
            || seems_key(id, help, code, self::code(&text).is_some())
            || windows == Some(false) && starts_as_key(id, code)
        {
            let is_sure = is_key(id, help, code) || windows == Some(false);
            (*kind, *value) = (Kind::KEY, code.into());
            if !is_sure {
                *why = Some(UNSURE);
            }
            return;
        }
    }
    // Nobody can press those here, but they have names.
    let is_button = |code: &i64| {
        (266..=281).contains(code) && (is_of_controller(id) || help.contains("Gamepad button"))
    };
    if whole(value).as_ref().is_some_and(is_button) && value.is_i64() {
        let buttons = (266..).zip(BUTTONS.map(str::to_owned));
        let names = [(-1, "None".to_owned())]
            .into_iter()
            .chain(buttons)
            .collect();
        if let Kind::Number { names: old, .. } = kind {
            *old = names;
        }
        return;
    }
    // As in `Lamp=1 : it burns`.
    let said = help.replace(&format!("{}=", own_name(id)), "");
    if let Some(on @ (0 | 1)) = value.as_i64().filter(|_| is_switch(id, &said)) {
        (*kind, *value) = (Kind::Toggle, (on == 1).into());
        return;
    }
    if let (Kind::Text, Some(now)) = (&*kind, value.as_str()) {
        look.words = choices(help, now);
        let is_level = words(own_name(id)).concat().ends_with("loglevel") && LEVELS.contains(&now);
        if look.words.is_empty() && is_level {
            look.words = LEVELS.map(str::to_owned).to_vec();
        }
    }
    if let Kind::Number { names, limits, .. } = kind {
        *names = self::names(&said);
        if names.is_empty() && !is_counted(&words(own_name(id))) {
            *names = two(&said);
        }
        // As in `0=red 1=blue 2=green` above a section of colours.
        if help.is_empty() {
            *names = self::names(&look.about);
            if names.len() > 2 && names.iter().any(|one| value.as_i64() == Some(one.0)) {
                // The names are in each list now.
                let lines = look.about.lines();
                let rest: Vec<_> = lines.filter(|one| starts(one, false).is_empty()).collect();
                look.about = rest.join("\n");
            } else {
                names.clear();
            }
        }
        // Else these are about something else.
        if !names
            .iter()
            .any(|(number, _)| value.as_i64() == Some(*number))
        {
            names.clear();
            let is_in = |l: &Limits| value.as_f64().is_some_and(|v| l.min <= v && v <= l.max);
            *limits = self::limits(help, !value.is_i64()).filter(is_in);
        }
    }
}

/// The buttons of a controller, as SKSE counts them from 266 on.
const BUTTONS: [&str; 16] = [
    "D-pad up",
    "D-pad down",
    "D-pad left",
    "D-pad right",
    "Start",
    "Back",
    "Left stick",
    "Right stick",
    "LB",
    "RB",
    "A button",
    "B button",
    "X button",
    "Y button",
    "LT",
    "RT",
];

fn is_of_controller(text: &str) -> bool {
    let has = |word: &String| ["gamepad", "controller", "xinput"].contains(&&**word);
    let text = text.replace("GamePad", "Gamepad");
    words(&text).iter().any(has)
}

/// The words that the explanation names for a text, in one line or below each other. Only if the
/// one that is there now is one of them.
fn choices(help: &str, now: &str) -> Vec<String> {
    let word = |text: &str| {
        let text = text.trim().trim_matches(['"', '\'', '`']);
        let is_word = text.starts_with(|c: char| c.is_ascii_alphabetic())
            && text
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "_-".contains(c));
        is_word.then(|| text.to_owned())
    };
    let is_it = |all: &Vec<String>| {
        (2..=20).contains(&all.len()) && all.iter().any(|one| one.eq_ignore_ascii_case(now))
    };
    let is_said = |rest: &str| {
        let has = |sign| rest.trim_start().starts_with(sign);
        rest.starts_with("  ") || has("- ") || has("= ")
    };
    // As in `- All - takes everything,` with more about it in the next lines.
    let points = help.lines().filter_map(|line| {
        let line = line.trim().strip_prefix("- ")?;
        let first = line.split(' ').next()?;
        word(first).filter(|_| is_said(&line[first.len()..]))
    });
    let points: Vec<_> = points.collect();
    if is_it(&points) {
        return points;
    }
    // As in `ON = only new ones. OFF = only old ones.`, which can go on in the next line.
    let named = help.lines().flat_map(|line| line.split(['.', ';']));
    let named = named.filter_map(|one| word(one.split_once(" = ")?.0));
    let named: Vec<_> = named.collect();
    // Else it is the same in two languages, with more in each line.
    let is_once = |one: &String| named.iter().filter(|other| *other == one).count() == 1;
    if is_it(&named) && named.iter().all(is_once) {
        return named;
    }
    let mut below = Vec::new();
    // A list can go on in the next line.
    let help = help.replace(",\n", ", ");
    for line in help.lines().chain([""]) {
        // As in `Options: Hold, Press or OFF. Hold is slower.`
        let line = line.trim().trim_end_matches('.');
        let all = line.split(". ").find_map(|line| {
            let (outside, inside) = brackets(line);
            // As in `Level of the log (debug, info or off)`, but not `A name (such as Oil, Wax)`.
            let is_all = !words(line).iter().any(|word| SOME.contains(&&**word));
            let inside = inside.into_iter().filter(|_| is_all);
            let list = outside.rsplit(':').next().unwrap_or_default().to_owned();
            [list].into_iter().chain(inside).find_map(|list| {
                let list = list.replace(" or ", ",").replace(",,", ",");
                [',', '|', '/'].into_iter().find_map(|sign| {
                    // As in `auto = like the game, en = English`.
                    let name = |one: &str| word(one.split(" = ").next().unwrap_or_default());
                    let all: Option<Vec<_>> = list.split(sign).map(name).collect();
                    all.filter(is_it)
                })
            })
        });
        if let Some(all) = all {
            return all;
        }
        // As in `auto - takes the best one`.
        let first = line.split([' ', '\t']).next().unwrap_or_default();
        match word(first) {
            Some(one) if line == first || is_said(&line[first.len()..]) => below.push(one),
            _ if is_it(&below) => return below,
            _ => below.clear(),
        }
    }
    Vec::new()
}

/// A text without what is in brackets, and what is in them.
fn brackets(text: &str) -> (String, Vec<String>) {
    let (mut outside, mut inside) = (String::new(), Vec::new());
    for part in text.split('(') {
        match part.split_once(')') {
            Some((one, rest)) => {
                inside.push(one.to_owned());
                outside.push_str(rest);
            }
            None => outside.push_str(part),
        }
    }
    (outside, inside)
}

/// Whether 0 and 1 are off and on, and nothing else is possible.
fn is_switch(id: &str, help: &str) -> bool {
    let names = names(help);
    if let [(0, off), (1, on)] = &names[..] {
        let is = |name: &str, words: &[&str]| {
            let word = name
                .split(|c: char| !c.is_alphanumeric())
                .next()
                .unwrap_or_default();
            words.iter().any(|w| word.eq_ignore_ascii_case(w))
        };
        let is_said = words(help)
            .iter()
            .any(|word| ["boolean", "bool"].contains(&&**word));
        return is_said
            || is(off, &["off", "disabled", "no", "false"])
                && is(on, &["on", "enabled", "yes", "true"]);
    }
    let own = words(own_name(id));
    let own = own.strip_prefix(&["force".to_owned()][..]).unwrap_or(&own);
    let said = words(help);
    let is_plain = matches!(own, [one] if ["enable", "enabled"].contains(&&**one));
    if says_what_none_does(own, help) {
        return true;
    }
    if !names.is_empty() || is_plain || said.iter().any(|word| word == "2") {
        return names.is_empty() && is_plain;
    }
    let text = format!(" {} ", said.join(" "));
    let says = |all: &[&str]| all.iter().any(|one| text.contains(&format!(" {one} ")));
    // As in `Light this many lamps. 0 disables`, `Its strength, 0 to 1` and `0 = off (0 - 3000)`.
    if says(&["this many", "0 to 1"]) || limits(help, false).is_some_and(|all| all.max > 1.0) {
        return false;
    }
    // As in `How many seconds it stays (0 = off)`.
    if says(&SWITCHES) || (says(&OFF) || says_what_one_does(help)) && !is_counted(own) {
        return true;
    }
    // As in `If scripts should wait`.
    if !is_counted(own)
        && !has_digit(&said)
        && (said.first().is_some_and(|word| WHETHER.contains(&&**word))
            || text.starts_with(" if ") && text.contains(" should "))
    {
        return true;
    }
    let ends = |words: &[&str]| {
        [own.first(), own.last()]
            .into_iter()
            .flatten()
            .any(|word| words.contains(&&**word))
    };
    // As in `EnableLamp` and `LampToggle`, or in `ShowLamps` if nothing says that it counts something.
    ends(&["enable", "enabled", "disable", "disabled"])
        || without_kind(own)
            .first()
            .is_some_and(|word| ["enable", "disable"].contains(&&**word))
        || own.len() > 1 && own.last().is_some_and(|word| word == "toggle")
        || (own.first().is_some_and(|word| VERBS.contains(&&**word)) || does_at_times(own))
            && own.len() > 1
            && !is_counted(own)
            && !has_digit(&said)
}

/// Whether `on`, `off`, `yes` or `no` is a switch. `Mode=off` can be something else too.
pub fn on_or_off(key: &str, now: &str, help: &str) -> Option<bool> {
    let now = now.to_lowercase();
    let on = match &*now {
        "on" | "yes" => true,
        "off" | "no" => false,
        _ => return None,
    };
    let all = choices(help, &now);
    let name = words(key);
    let is_level = name.concat().ends_with("loglevel");
    (all.len() < 3 && !is_level && !is_counted(&name)).then_some(on)
}

/// As in `0 = hide the lamp` for `ShowLamp`, with no other number.
fn says_what_none_does(name: &[String], help: &str) -> bool {
    let (Some(verb), [at]) = (name.first(), &starts(help, false)[..]) else {
        return false;
    };
    let others = words(help)
        .iter()
        .filter(|word| has_digit(std::slice::from_ref(word)))
        .count();
    at.2 == 0 && others == 1 && VERBS.contains(&&**verb) && !is_counted(name)
}

/// As in `0 burns all night, 1 waits for the evening`, which could be about anything if it was not
/// about two things that somebody does.
fn two(help: &str) -> Vec<(i64, String)> {
    let all = names_of(help, true);
    let does = |(_, name): &(i64, String)| {
        name.split_once(' ')
            .is_some_and(|(verb, _)| verb.len() > 3 && verb.ends_with('s'))
    };
    let is_two = all.len() == 2 && all[0].0 == 0 && all.iter().all(does);
    if is_two { all } else { Vec::new() }
}

/// As in `1 = show a message when it burns`, with no other number.
fn says_what_one_does(help: &str) -> bool {
    let all: Vec<_> = help
        .lines()
        .flat_map(|line| starts(line, false).into_iter().map(move |one| (line, one)))
        .collect();
    let [(line, (0, name, 1))] = all[..] else {
        return false;
    };
    let does = words(&line[name..]);
    does.len() > 2 && !has_digit(&does) && !AMOUNTS.contains(&&*does[0])
}

/// The name of a setting in its file, without its section or the objects around it.
fn own_name(id: &str) -> &str {
    let name = id.split(':').next().unwrap_or_default();
    name.rsplit('/').next().unwrap_or_default()
}

/// As in `Use a big number like 1000000 if you don't want a key`.
pub fn wants_big_number(help: &str) -> bool {
    help.to_lowercase().contains("big number")
}

/// The words of a name without the letter for its kind, which only some files have.
pub fn bare_name(id: &str) -> String {
    let name = words(own_name(id));
    match &name[..] {
        [kind, rest @ ..] if kind.len() == 1 && !rest.is_empty() => rest.join(" "),
        all => all.join(" "),
    }
}

/// Whether this only says how a plugin reads its file, such as `Version` or `iConfigVersion`. With
/// another number there, it can throw the whole file away.
pub fn is_mark(id: &str) -> bool {
    let name = words(own_name(id));
    let name = match &name[..] {
        [kind, rest @ ..] if kind.len() == 1 => rest,
        all => all,
    };
    let of = [
        "config", "file", "format", "ini", "json", "schema", "settings",
    ];
    match name {
        [version] => version == "version",
        [what, version] => version == "version" && of.contains(&&**what),
        _ => false,
    }
}

fn is_counted(name: &[String]) -> bool {
    name.iter().any(|word| COUNTED.contains(&&**word))
}

fn has_digit(words: &[String]) -> bool {
    words
        .iter()
        .any(|word| word.starts_with(|c: char| c.is_ascii_digit()))
}

/// What the library spdlog, which most plugins use, knows as `LogLevel`.
const LEVELS: [&str; 7] = ["trace", "debug", "info", "warn", "error", "critical", "off"];

/// What a text says of a number that is only 0 or 1.
const SWITCHES: [&str; 12] = [
    "0 or 1",
    "1 or 0",
    "0 1",
    "1 0",
    "1 to enable",
    "1 to turn",
    "1 enable",
    "1 enabled",
    "1 enables",
    "1 on",
    "boolean",
    "bool",
];
/// The same, but others can be numbers.
const OFF: [&str; 16] = [
    "turn this on",
    "turn this off",
    "enabled by default",
    "disabled by default",
    "set to 1",
    "set to 0",
    "set it to 1",
    "set it to 0",
    "set this to 1",
    "set this to 0",
    "0 to disable",
    "0 to turn",
    "0 disable",
    "0 disabled",
    "0 disables",
    "0 off",
];
/// What 1 can be where other numbers are possible too, as in `1 = normal speed of the game`.
const AMOUNTS: [&str; 14] = [
    "off", "disabled", "no", "none", "normal", "same", "default", "vanilla", "full", "original",
    "one", "as", "like", "every",
];
/// Where more is possible than a text names.
const SOME: [&str; 6] = ["example", "examples", "eg", "g", "such", "like"];
/// How the explanation of a switch starts.
const WHETHER: [&str; 5] = ["whether", "enable", "enables", "disable", "disables"];
const VERBS: [&str; 19] = [
    "show", "hide", "use", "allow", "disallow", "skip", "is", "has", "should", "can", "only",
    "ignore", "keep", "prevent", "do", "exclude", "fix", "match", "log",
];
/// As in `SaveInCombat`, `CloseOnSelection` and `PauseGameWhileOpen`.
fn does_at_times(name: &[String]) -> bool {
    let is_one = |word: &String, of: &[&str]| of.contains(&&**word);
    let [first, between @ .., _] = name else {
        return false;
    };
    is_one(
        first,
        &[
            "save", "close", "stop", "pause", "create", "reset", "start", "clear",
        ],
    ) && between.iter().any(|word| {
        is_one(
            word,
            &["in", "on", "while", "when", "before", "after", "during"],
        )
    })
}

/// Names of numbers that can be more than 1.
#[rustfmt::skip]
const COUNTED: [&str; 46] = [
    "count", "number", "num", "amount", "delay", "time", "duration", "interval", "timeout", "level",
    "max", "min", "maximum", "minimum", "limit", "mode", "type", "style", "color", "colour", "index",
    "id", "size", "scale", "rate", "speed", "chance", "distance", "range", "radius", "key",
    "threshold", "percent", "multiplier", "mult", "opacity", "alpha", "version", "seconds", "ms",
    "milliseconds", "minutes", "hours", "days", "frames", "strength",
];

/// The words of a text or of a name such as `ShowLamps`, in lower case. `0/1` is two of them.
fn words(text: &str) -> Vec<String> {
    let mut words = vec![String::new()];
    let mut was_small = false;
    let mut letters = text.chars().peekable();
    while let Some(c) = letters.next() {
        // `UIKey` is two too.
        let is_last = letters.peek().is_some_and(|next| next.is_lowercase());
        let is_new = c.is_uppercase() && (was_small || is_last);
        was_small = c.is_lowercase() || c.is_ascii_digit();
        if is_new || !c.is_alphanumeric() {
            words.push(String::new());
        }
        if let Some(word) = words.last_mut().filter(|_| c.is_alphanumeric()) {
            word.extend(c.to_lowercase());
        }
    }
    words.retain(|word| !word.is_empty());
    words
}

/// The names for all numbers of a slider, if its explanation has them. If only the ends of an
/// amount have one, as in `0 = hidden, 1 = full`, the slider stays.
pub fn all_names(
    help: &str,
    min: Option<f64>,
    max: Option<f64>,
    step: Option<f64>,
) -> Vec<(i64, String)> {
    let names = names(help);
    let ends = [names.first(), names.last()].map(|end| end.map(|(number, _)| *number as f64));
    if ends == [min, max] && step.is_none_or(|step| step.fract() == 0.0) {
        names
    } else {
        Vec::new()
    }
}

/// The number of `0x1F`.
pub fn code(text: &str) -> Option<i64> {
    let digits = text.strip_prefix("0x").or(text.strip_prefix("0X"))?;
    let is_code = digits.chars().all(|c| c.is_ascii_hexdigit());
    i64::from_str_radix(digits, 16).ok().filter(|_| is_code)
}

const OF_SKSE: [&str; 5] = [
    "scancode",
    "scan code",
    "scan-code",
    "scan_code",
    "directinput",
];
/// Only if it is clear that the code is that of SKSE. Windows has other ones.
fn is_key(id: &str, help: &str, code: i64) -> bool {
    // As in `HotkeyTapMs`.
    let last = words(own_name(id)).pop().unwrap_or_default();
    let is_amount = last != "key" && COUNTED.contains(&&*last);
    let (id, help) = (id.to_lowercase(), help.to_lowercase());
    let has = |text: &str, words: &[&str]| words.iter().any(|word| text.contains(word));
    // 1 is Escape, which nobody has as a hotkey. It is "on" for a second key, such as Shift.
    let is_code = (-1..=281).contains(&code) && code != 1;
    is_code
        && !is_amount
        && has(&id, &["key", "scancode"])
        && !has(&id, &["gamepad", "controller"])
        && (has(&id, &OF_SKSE) || has(&help, &OF_SKSE))
        && !help.contains("virtual")
}

/// As `iKeyNextLamp` in a file that says that it has scan codes.
fn starts_as_key(id: &str, code: i64) -> bool {
    let words = words(own_name(id));
    let words = without_kind(&words);
    let is_named = words.len() > 1 && words[0] == "key" && !is_counted(&words[1..]);
    is_named && code != 1 && (-1..=281).contains(&code)
}

/// `i enable lamp` without the `i`, which only says what kind of value it is.
fn without_kind(words: &[String]) -> &[String] {
    match words {
        [kind, rest @ ..] if ["b", "f", "i", "s", "u"].contains(&&**kind) => rest,
        _ => words,
    }
}

/// Whether the name says that it is a key, and the code is one of SKSE. Nearly all plugins use those.
fn seems_key(id: &str, help: &str, code: i64, is_hex: bool) -> bool {
    let is_other = |word: &String| ["virtual", "vk"].contains(&&**word);
    // `ToggleKeys = 0x23` can have several, and `ToggleKeys = 2` can say how many there are.
    has_name_of_key(id, help, is_hex)
        && (code == -1
            || code == 0 && own_name(id).to_lowercase().ends_with("code")
            || code > 1 && windows_of(code).is_some()
            || (256..=281).contains(&code))
        && ![words(id), words(help)].concat().iter().any(is_other)
}

fn is_key_word(word: &String) -> bool {
    matches!(
        &**word,
        "key"
            | "hotkey"
            | "keycode"
            | "hotkeycode"
            | "scancode"
            | "keybind"
            | "keybinding"
            | "shortcut"
    )
}

/// Whether its name or its headline says that it is a key.
pub fn can_be_key(id: &str) -> bool {
    has_name_of_key(id, "", false)
}

/// As `Toggle` below `[Hotkeys]`, where a time can stand too.
fn is_among_keys(id: &str) -> bool {
    let place = id.split_once(':').map_or("", |(_, section)| section);
    let all = ["keys", "hotkeys", "keybinds", "keybindings"];
    let is_place = match &words(place)[..] {
        [.., key, binds] if key == "key" && ["binds", "bindings"].contains(&&**binds) => true,
        [.., last] => is_key_word(last) || all.contains(&&**last),
        [] => false,
    };
    is_place && !is_counted(&words(own_name(id)))
}

/// `has_many` if its value is several keys, as in `0x2A+0x2F`.
fn has_name_of_key(id: &str, help: &str, has_many: bool) -> bool {
    let mut words = words(own_name(id));
    // As in `iKey1`.
    if let Some(last) = words.last_mut() {
        let length = last.trim_end_matches(|c: char| c.is_ascii_digit()).len();
        // `iKeyAlt2` is another key for the same, but `iKeyAlt` says whether Alt is held.
        let is_other = length < last.len() && last[..length] == *"alt";
        last.truncate(if is_other { 0 } else { length });
    }
    words.retain(|word| !word.is_empty());
    let has_many = has_many || help.to_lowercase().contains("combination");
    let is_named = words.last().is_some_and(is_key_word)
        || has_many
            && words
                .last()
                .is_some_and(|word| ["keys", "hotkeys"].contains(&&**word))
        || matches!(&words[..], [.., a, b] if (is_key_word(a) || a == "scan") && b == "code");
    let is_named = is_named || is_among_keys(id);
    is_named && !is_of_controller(id) && !is_of_controller(help)
}

/// The smallest and the largest number, if the text names only two that can be them.
fn limits(help: &str, has_point: bool) -> Option<Limits> {
    let mut all = help.lines().flat_map(ranges);
    // Some say the same again in another language.
    let (min, max) = all.next().filter(|first| all.all(|one| one == *first))?;
    let has_point = has_point || min.contains('.') || max.contains('.');
    let (min, max) = (min.parse::<f64>().ok()?, max.parse::<f64>().ok()?);
    // About a hundred steps, but one of 1 for whole numbers.
    let step = if has_point {
        10_f64.powf(((max - min) / 90.0).log10().floor())
    } else {
        1.0
    };
    (min < max).then_some(Limits { min, max, step })
}

/// All `0.5 - 2` in a line. Not those in a date, a version or the middle of a sentence.
fn ranges(line: &str) -> Vec<(&str, &str)> {
    let mut all = Vec::new();
    let mut from = 0;
    while let Some(at) = line[from..].find(|c: char| c.is_ascii_digit()) {
        let (start, end) = number(line, from + at);
        from = end;
        let before = line[..start].trim_end().to_lowercase();
        let word = before.rsplit(' ').next().unwrap_or_default();
        let mut signs = vec!["to ", "-", "–", "—", "~", "...", ".."];
        if word == "between" {
            signs.push("and ");
        }
        let rest = line[end..].trim_start();
        let Some(rest) = signs.iter().find_map(|sign| rest.strip_prefix(sign)) else {
            continue;
        };
        let rest = rest.trim_start();
        let digits = rest.strip_prefix('-').unwrap_or(rest);
        if !digits.starts_with(|c: char| c.is_ascii_digit()) {
            continue;
        }
        let (second, last) = number(line, line.len() - digits.len());
        let words = ["between", "range", "from", "is", "are", "value", "values"];
        let is_start = before.is_empty()
            || words.contains(&word)
            || before.ends_with(['(', '[', '.', ',', ';', ':', '=']);
        let after = line[last..].trim_start_matches('%').trim_end();
        let is_end = ["value between", "values between"]
            .iter()
            .any(|end| before.ends_with(end))
            || after.is_empty()
            || after == "."
            // As in `0..3: how strong it is`, but not in `60-90: dim, 90-120: dark`.
            || after.starts_with(':') && &line[start..end] == "0"
            || [". ", ")", "]", ",", ";", " ("]
                .iter()
                .any(|end| after.starts_with(end));
        // These are only good numbers, and others are possible.
        let only = [
            "recommend",
            "suggest",
            "vanilla",
            "usually",
            "typical",
            "e.g",
        ];
        if is_start && is_end && !only.iter().any(|word| before.contains(word)) {
            all.push((&line[start..end], &line[second..last]));
        }
    }
    all
}

/// Where the number with this digit starts and ends.
fn number(line: &str, digit: usize) -> (usize, usize) {
    let digits = |from: usize| {
        let rest = &line[from..];
        from + rest
            .find(|c: char| !c.is_ascii_digit())
            .unwrap_or(rest.len())
    };
    let mut end = digits(digit);
    if line[end..].starts_with('.') && digits(end + 1) > end + 1 {
        end = digits(end + 1);
    }
    let before = line[..digit].strip_suffix('-');
    let is_minus = before.is_some_and(|before| !before.ends_with(|c: char| c.is_alphanumeric()));
    (digit - usize::from(is_minus), end)
}

/// The numbers with their names, or nothing if it is not clear that these are all.
pub fn names(help: &str) -> Vec<(i64, String)> {
    let clear = names_of(help, false);
    if !clear.is_empty() || help.contains([':', '=']) {
        return clear;
    }
    // As in `0 always, 1 at night, 2 never`. Only two could be about anything.
    let all = names_of(help, true);
    if all.len() > 2 { all } else { Vec::new() }
}

fn names_of(help: &str, plain: bool) -> Vec<(i64, String)> {
    let mut all = Vec::<(i64, String)>::new();
    let is_whole = |all: &[(i64, String)]| {
        let mut numbers: Vec<_> = all.iter().map(|(number, _)| *number).collect();
        numbers.sort_unstable();
        let first = numbers.first().map_or(2, |number| *number);
        // Four with a gap are still a list, as `0, 3, 4, 5, 6`. But 1, 2, 4 and 8 can be added up.
        let has_gaps = || {
            let last = numbers.last().map_or(0, |number| *number);
            let rises = numbers.windows(2).all(|two| two[0] < two[1]);
            let adds_up = numbers.iter().all(|number| number.count_ones() < 2);
            numbers.len() > 3 && rises && !adds_up && last < first + 2 * numbers.len() as i64
        };
        (-1..=1).contains(&first)
            && numbers.len() > 1
            && (numbers.iter().copied().eq(first..first + all.len() as i64) || has_gaps())
    };
    for line in help.lines() {
        let starts = starts(line, plain);
        // The same once more, in another language.
        let is_again = |(_, _, number): &_| all.iter().any(|(old, _)| old == number);
        if is_whole(&all) && starts.len() > 1 && starts.iter().all(is_again) {
            break;
        }
        for (at, &(_, name, number)) in starts.iter().enumerate() {
            let end = starts.get(at + 1).map_or(line.len(), |next| next.0);
            all.push((number, short(&line[name..end])));
        }
    }
    // Here with one number in each line.
    let (first, second) = all.split_at(all.len() / 2);
    if first
        .iter()
        .map(|one| one.0)
        .eq(second.iter().map(|one| one.0))
    {
        all.truncate(first.len());
    }
    let mut names: Vec<_> = all.iter().map(|(_, name)| name).collect();
    names.sort();
    names.dedup();
    let is_clear = names.len() == all.len() && !names.iter().any(|name| name.is_empty());
    if !is_whole(&all) || !is_clear {
        return Vec::new();
    }
    all.sort();
    all
}

/// Where each `0 = ` starts and ends in a line, and its number. If `plain`, also `0 off, 1 on`.
fn starts(line: &str, plain: bool) -> Vec<(usize, usize, i64)> {
    let mut all = Vec::new();
    let mut from = 0;
    while let Some(at) = line[from..].find(|c: char| c.is_ascii_digit()) {
        let mut start = from + at;
        let digits = &line[start..];
        let end = start
            + digits
                .find(|c: char| !c.is_ascii_digit())
                .unwrap_or(digits.len());
        from = end;
        if line[..start].ends_with('-') {
            start -= 1;
        }
        let before = &line[..start];
        let is_alone = before.is_empty() || before.ends_with([' ', '\t', '(', '[']);
        let Some(number) = line[start..end].parse().ok().filter(|_| is_alone) else {
            continue;
        };
        let after = line[end..].trim_start();
        // As in `0 (default) = off`.
        let word = after
            .strip_prefix('(')
            .and_then(|after| after.split_once(')'));
        let after = match word.map(|(_, after)| after.trim_start()) {
            Some(rest) if rest.starts_with(['=', ':']) => rest,
            _ => after,
        };
        let signs = ["=>", "->", "=", ":", ")", "-", "–", "—", "is"];
        let Some(sign) = signs.iter().find(|sign| after.starts_with(**sign)) else {
            // A table, as in `0  Left   1  Right`.
            let is_wide = |space: &str| space.starts_with("  ") || space.starts_with('\t');
            let is_first = before.trim().is_empty() || is_wide(&before[before.trim_end().len()..]);
            let is_table = is_first && is_wide(&line[end..line.len() - after.len()]);
            let is_plain =
                plain && (before.trim().is_empty() || before.trim_end().ends_with([',', ';', '.']));
            if (is_table || is_plain) && after.starts_with(char::is_alphabetic) {
                all.push((start, line.len() - after.len(), number));
            }
            continue;
        };
        let name = &after[sign.len()..];
        let is_equal = sign.contains(['=', '>']);
        // Else it can be a range or a time, or a number in a sentence.
        let before = before.trim_end();
        let is_start = before.trim_start_matches(['-', '*', '•', ' ']).is_empty()
            || before.ends_with([',', ';', '|', '.', ':', '(', '[', '/'])
            || before.ends_with(" or")
            || before.ends_with(" and");
        if !is_equal && !(is_start && name.starts_with([' ', '\t'])) {
            continue;
        }
        let name = name.trim_start();
        // As in `0 is a ring`, but not in `1 is default, 2 is the most`.
        if *sign == "is" && (name.starts_with("default") || name.starts_with("the default")) {
            continue;
        }
        let is_name = |c: char| c.is_alphabetic() || is_equal && c.is_ascii_digit();
        // As in `1 - + Warnings`, and `0: "[name]"`.
        if name.starts_with(is_name) || name.starts_with("+ ") || name.starts_with('"') {
            all.push((start, line.len() - name.len(), number));
        }
    }
    all
}

/// The first sentence, without what is around the list.
fn short(name: &str) -> String {
    let quoted = name.strip_prefix('"').and_then(|name| name.split_once('"'));
    if let Some((name, _)) = quoted {
        return name.trim().into();
    }
    let mut open = 0;
    let end = name.char_indices().find(|&(at, c)| {
        open += match c {
            '(' | '[' => 1,
            ')' | ']' => -1,
            _ => 0,
        };
        open < 0 || c == '.' && name[at + 1..].starts_with(' ')
    });
    let name = end.map_or(name, |(at, _)| &name[..at]);
    let words: Vec<_> = name.split_whitespace().collect();
    let name = words.join(" ");
    // What goes on in the next line is not there.
    let name = match name.rfind('(') {
        Some(at) if at > 0 && open > 0 => &name[..at],
        _ => &*name,
    };
    let name = name.trim_end_matches([',', ';', '|', '.', '/', ':', '-', ' ']);
    let name = [" or", " and"]
        .iter()
        .fold(name, |name, word| name.strip_suffix(word).unwrap_or(name));
    let mut letters = name.chars();
    let first = letters.next().into_iter().flat_map(char::to_uppercase);
    let name: String = first.chain(letters).collect();
    match name.char_indices().nth(LONG) {
        Some((end, _)) => {
            let end = name[..end].rfind(' ').unwrap_or(end);
            format!("{}…", name[..end].trim_end_matches([',', ' ']))
        }
        None => name,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::menus::Place;

    fn said(help: &str) -> String {
        let all = names(help)
            .into_iter()
            .map(|(number, name)| format!("{number} {name}"));
        all.collect::<Vec<_>>().join(" | ")
    }

    #[test]
    fn the_names_of_numbers_are_found_in_many_forms() {
        for (help, expected) in [
            (
                "Fights.\n0 - off, 1 - player only, 2 - all",
                "0 Off | 1 Player only | 2 All",
            ),
            (
                "0 = none\n1 = some, or many\n2 = all.",
                "0 None | 1 Some, or many | 2 All",
            ),
            (
                "What burns. 0=Oil (old), 1=Wax. Needs a lamp.",
                "0 Oil (old) | 1 Wax",
            ),
            ("0=Low 1=Mid\n2=High", "0 Low | 1 Mid | 2 High"),
            (
                "The page [0: Quests, 1: System] (default: 1)",
                "0 Quests | 1 System",
            ),
            ("On at once: 1 = on; 0 = off.", "0 Off | 1 On"),
            ("* 1) Left\n* 2) Right", "1 Left | 2 Right"),
            (
                "Where it is.\n  0  Left     1  Middle (default)\n  2  Right    3\tNowhere",
                "0 Left | 1 Middle (default) | 2 Right | 3 Nowhere",
            ),
            ("0 - Errors\n1 - + Warnings", "0 Errors | 1 + Warnings"),
            (
                "(EN) 0=nothing; 1=some\n(DE) 0=nichts; 1=einige",
                "0 Nothing | 1 Some",
            ),
            ("0 (default) = far (as\nbefore). 1 = near", "0 Far | 1 Near"),
            (
                "Views. 0 Lit, 1 By level, 2 None at all.",
                "0 Lit | 1 By level | 2 None at all",
            ),
            ("0 lamps, 1 candle", ""),
            ("0 = far, 1 = near\n0 = both", ""),
            (
                "Wo:\n0 = fern\n1 = nah\nWhere:\n0 = far\n1 = near",
                "0 Fern | 1 Nah",
            ),
            (
                "0: \"[name]\"\n1: \"[name]. [title]\"",
                "0 [name] | 1 [name]. [title]",
            ),
            ("-1 -> always\n0 -> never", "-1 Always | 0 Never"),
            ("0 - left or 1 - right", "0 Left | 1 Right"),
            ("0 - left and 1 - right", "0 Left | 1 Right"),
            ("The sign: 0 is a key, 1 is a ring.", "0 A key | 1 A ring"),
            ("0 blocks it, 1 is default, 2 is the most.", ""),
            (
                "0=Oil, 3=Wax, 4=Gas (new), 5=Fat 3.1, 6=Fat 4",
                "0 Oil | 3 Wax | 4 Gas (new) | 5 Fat 3.1 | 6 Fat 4",
            ),
            ("1 = left, 2 = right, 4 = up, 8 = down", ""),
            ("0 = off, 100 = low, 200 = more, 300 = most", ""),
            (
                "0 = auto      - what fits\n1 = 60 fps",
                "0 Auto - what fits | 1 60 fps",
            ),
        ] {
            assert_eq!(said(help), expected, "{help}");
        }
        let long = format!("0 = off\n1 = {}", "word ".repeat(20));
        let [_, (_, name)] = &names(&long)[..] else {
            panic!()
        };
        assert!(
            name.ends_with("word…") && name.chars().count() <= LONG + 1,
            "{name}"
        );
    }

    #[test]
    fn the_smallest_and_the_largest_number_are_found() {
        for (help, expected) in [
            ("How bright (0.0-2.0).", "0 2 0.01"),
            ("Range 0 - 200, default 12", "0 200 1"),
            (
                "Hours.\nValid range: -20 - 20. Negative ones turn it.",
                "-20 20 1",
            ),
            ("VALUE = 5.0 - 300.0", "5 300 1"),
            ("Valid values are 0.0–1.0.", "0 1 0.01"),
            ("Logs for each fire, 1 to 6. Needs an axe.", "1 6 1"),
            ("Between 0 and 100% (default 50)", "0 100 1"),
            ("How loud [0..10]", "0 10 1"),
            ("Between 5 - 10.", "5 10 1"),
            ("(0-1.5)", "0 1.5 0.01"),
            ("(0.5-3)", "0.5 3 0.01"),
            ("From -1.5 to -0.5", "-1.5 -0.5 0.01"),
            ("0.05 - 1.0", "0.05 1 0.01"),
            ("(1.0-24.0)", "1 24 0.1"),
            ("For unusual lamps. 0.0 - 1.0.", "0 1 0.01"),
            ("Valid values between 0.0 and 1.0 for a lamp", "0 1 0.01"),
            ("0 ~ 100", "0 100 1"),
            (
                "How long. 0 - 1.5 (Default: 1)\n0 ~ 1.5 (Standard: 1)",
                "0 1.5 0.01",
            ),
            ("0..3: how bright it is, 1 as it was", "0 3 1"),
        ] {
            let l = limits(help, false).expect(help);
            assert_eq!(
                format!("{} {} {}", l.min, l.max, l.step),
                expected,
                "{help}"
            );
        }
        assert_eq!(limits("(0-5)", true).unwrap().step, 0.01);
        for help in [
            "",
            "Recommended setting (0.85-0.90).",
            "How many (vanilla ~200-300)",
            "Good ones (e.g. 3 - 5)",
            "Since 2026-09-22, 10:30-11:30",
            "Since 1.0-1.6.1170",
            "3000-6000: far, 6000-9000: farther",
            "3000-6000: far",
            "Low (0-5), high (6-10)",
            "Preset 0-3 for all",
            "Preset 0-3.",
            "Good: 3 and 5.",
            "Falls from 5 - 10 metres",
            "(5-0)",
            "Up 3 and 5",
            "Burns between 3 and 5 hours",
            "Fire 5",
            "(0-)",
        ] {
            assert_eq!(limits(help, false), None, "{help}");
        }
    }

    #[test]
    fn what_does_not_fit_the_value_is_about_something_else() {
        let of = |help: &str, value: Value| {
            let mut setting = Setting {
                id: "Lamp".into(),
                help: help.into(),
                value,
                kind: Kind::number(false),
                group: String::new(),
                title: String::new(),
                place: Place::Plugin,
                default: Value::Null,
                missing: false,
                kept: None,
                failed: None,
                why: None,
                needs: None,
                look: crate::menus::Look::default(),
            };
            explain(&mut setting, None);
            let Kind::Number { names, limits, .. } = setting.kind else {
                panic!()
            };
            (names.len(), limits.map(|l| l.step))
        };
        let names = "0 = far, 1 = near";
        assert_eq!(of(names, 1.into()), (2, None));
        assert_eq!(of(names, 2.into()), (0, None));
        assert_eq!(of("(1-5)", 5.into()), (0, Some(1.0)));
        assert_eq!(of("(1-5)", 1.0.into()), (0, Some(0.01)));
        assert_eq!(of("(1-5)", 0.into()), (0, None));
        assert_eq!(of("(1-5)", 6.into()), (0, None));
    }

    #[test]
    fn the_version_of_a_file_is_no_setting() {
        for id in [
            "Version:General",
            "iConfigVersion:Main",
            "a/b/version",
            "file_version",
        ] {
            assert!(is_mark(id), "{id}");
        }
        for id in [
            "ShowVersion",
            "fCurrentVersion:Custom",
            "Version/Lamp",
            "Versions",
            "Lamp",
        ] {
            assert!(!is_mark(id), "{id}");
        }
    }

    #[test]
    fn a_switch_has_only_two_numbers() {
        for (id, help, expected) in [
            ("Lamp:Main", "0 = off (default), 1 = on", true),
            ("Lamp:Main", "Set to 1 to enable it", true),
            ("Lamp:Main", "Burns at night (0/1)", true),
            ("Lamp:Main", "Boolean. Burns at night", true),
            ("Lamp:Main", "Costs 10 or 100 gold", false),
            ("Lamps/showSmoke", "", true),
            ("bUseOil:Main", "", false),
            ("UseOil:Main", "Burns longer", true),
            ("UseOil:Main", "Litres, up to 5", false),
            ("ShowDelay:Main", "", false),
            ("ShowMaxLamps", "", false),
            ("SaveInCombat:Main", "", true),
            ("Save after combat", "", true),
            ("SaveAfterSeconds", "", false),
            ("SaveOn", "", false),
            ("ExcludeLamp", "", true),
            ("LogLevel", "", false),
            ("toggleLampIfInHouse:Keys", "", false),
            ("Shower:Main", "", false),
            ("Show", "", false),
            ("Lamp:Main", "1 = Enabled\n0 = Disabled", true),
            ("Lamp:Main", "0 = off, 1 = on, 2 = both", false),
            ("Lamp:Main", "0 = off, 1 = low", false),
            ("EnableLamp", "-1 = by day, 0 = never", false),
            ("ForceEnableLamp", "", true),
            ("Lamp:Main", "0 = office, 1 = on the road", false),
            ("Lamp:Main", "1 = off, 2 = on", false),
            ("Lamp:Main", "Boolean. 1 = lights it, 0 = does not", true),
            ("Lamp:Main", "", false),
            ("Enable:Main", "", true),
            ("EnableLamp", "Lights it, since 1.2.", false),
            ("ForceEnable", "Lights it", true),
            ("LampEnabled:Main", "Lights it", true),
            ("Disable Lamp", "0 off 1 on 2 both", false),
            ("Enabler", "Who lights it", false),
            ("Lamp:Enable", "", false),
            (
                "iBurnSeconds:Main",
                "How many seconds it burns (0 = off).",
                false,
            ),
            ("Enable:Main", "Works since 1.21, up to 2 lamps", true),
            ("Lamp:Main", "If the lamp should burn at night", true),
            ("Lamp:Main", "Whether it burns", true),
            ("Lamp:Main", "If it is 0, nothing should burn", false),
            ("Lamp:Main", "Set this to 0 if you like it dark", true),
            ("MaxLamps:Main", "Set to 0 for no limit", false),
            ("Lamp:Main", "1 = stop the lamp (at once)", true),
            ("Lamp:Main", "More light.\n1: lamps burn at night", true),
            ("Lamp:Main", "1 = normal light of lamps", false),
            ("Lamp:Main", "1 = near", false),
            ("Lamp:Main", "1 = show the lamp, 3 = show all lamps", false),
            ("LampSpeed:Main", "1 = burns like a candle", false),
            (
                "Lamp:Main",
                "Turn this on at night. Disabled by default.",
                true,
            ),
            ("LampCount:Main", "Turn this off at night", false),
            (
                "SampleLamps:Main",
                "Light this many lamps. 0 disables.",
                false,
            ),
            (
                "LampShape:Main",
                "How round it is, 0 to 1. 0 = a square",
                false,
            ),
            ("LampStart:Main", "0 = off (0 - 3000)", false),
            ("iEnableLamps:Main", "", true),
            ("iShowLamps:Main", "", false),
            ("LampsToggle:Main", "", true),
            ("Toggle:Main", "", false),
            ("DisallowLamps:Main", "No lamps while sneaking", true),
            ("ShowLamp:Main", "0 = hide the lamp", true),
            ("Lamp:Main", "0 = hide the lamp", false),
            ("ShowLampSize:Main", "0 = as it is", false),
            ("ShowLamp:Main", "0 = hide the lamp, up to 5", false),
        ] {
            assert_eq!(is_switch(id, help), expected, "{id} {help}");
        }
    }

    #[test]
    fn a_file_says_whose_numbers_it_has_for_keys() {
        for (text, expected) in [
            (
                "The key for the menu, 0x24 is Home. F1-F12 keys range from 0x70 to 0x7B",
                Some(true),
            ),
            ("0x4F = O", Some(true)),
            ("Default: 121 (F10)", Some(true)),
            ("See the list of virtual-key codes", Some(true)),
            ("210 = Insert", Some(false)),
            (
                "F1 = 59, F2 = 60, Enter = 28, 13 is the one with =",
                Some(false),
            ),
            ("DXScanCodes (1-255)", Some(false)),
            ("A virtual key code, not a scan code", None),
            ("A 30 minute pause", None),
            ("The key for the menu", None),
            ("", None),
        ] {
            assert_eq!(of_windows(text), expected, "{text}");
        }
    }

    #[test]
    fn a_number_with_the_name_of_a_key_is_one() {
        for (id, help, code, expected) in [
            ("Hotkey:Main", "", 34, true),
            ("iToggleKey2:Main", "Lights it", 34, true),
            ("Menu/openKeyCode", "", 199, true),
            ("light_key", "", -1, true),
            ("iLeftHandKeyAlt2:Main", "", 281, true),
            ("iToggleKeyAlt:Main", "", 56, false),
            ("Hotkey:Main", "", 0, false),
            ("Hotkey:Main", "", 1, false),
            // F1 of Windows.
            ("Hotkey:Main", "", 112, false),
            ("Hotkey:Main", "A virtual key", 34, false),
            ("GamepadKey", "", 34, false),
            ("KeyDelay", "", 34, false),
            ("Keywords", "", 34, false),
            ("Monkey:Main", "", 34, false),
        ] {
            assert_eq!(
                seems_key(id, help, code, false),
                expected,
                "{id} {help} {code}"
            );
        }
    }

    #[test]
    fn a_slider_has_names_only_if_all_its_numbers_do() {
        let help = "0 = off, 1 = some, 2 = all";
        assert_eq!(all_names(help, Some(0.0), Some(2.0), None).len(), 3);
        assert_eq!(all_names(help, Some(0.0), Some(2.0), Some(1.0)).len(), 3);
        assert_eq!(all_names(help, Some(0.0), Some(2.0), Some(0.05)), []);
        for (min, max) in [
            (Some(0.0), Some(3.0)),
            (Some(1.0), Some(2.0)),
            (None, Some(2.0)),
            (None, None),
        ] {
            assert_eq!(all_names(help, min, max, None), [], "{min:?} {max:?}");
        }
        assert_eq!(all_names("How much", None, None, None), []);
    }

    #[test]
    fn a_key_is_only_one_if_the_file_says_whose_code_it_is() {
        for (id, help, code, expected) in [
            (
                "ToggleKey:UI",
                "A DirectInput scan code. 210 = Insert.",
                210,
                true,
            ),
            ("KeyboardScanCode1:Magic", "", 2, true),
            ("Open:Hotkeys", "DXScanCodes (1-255)", -1, true),
            ("ToggleKey:UI", "The key", 210, false),
            (
                "ToggleKey:UI",
                "A virtual key code, not a scan code",
                36,
                false,
            ),
            (
                "ToggleKeyShift",
                "Hold Shift too. The scan code is above.",
                1,
                false,
            ),
            ("ToggleKey:UI", "A scan code", 282, false),
            ("GamepadKey", "Scancode or button", 12, false),
            ("Threads", "For the scan code reader", 4, false),
            ("HotkeyTapMs", "Below the scan code", 200, false),
        ] {
            assert_eq!(is_key(id, help, code), expected, "{id} {help}");
        }
        assert_eq!(code("0xD2"), Some(210));
        assert_eq!(code("0X1f"), Some(31));
        assert_eq!([code("0x"), code("0x+1"), code("D2")], [None; 3]);
    }

    #[test]
    fn what_is_not_clear_stays_a_number() {
        for help in [
            "",
            "0 = off",
            "From 0 - 100",
            "Between 1 - fast and 2 - slow",
            "At 10:30 or 11:30",
            "Since v0.1 - old, v0.2 - new",
            "1 = low, 10 = high",
            "5 = low, 6 = high",
            "0 = Red, 1 = Blue, 2 = Red",
            "0 = Red, 0 = Blue, 1 = Green",
            "0 = 1 = on",
            "1-handed, 2-legged",
            "0 = off, 1 = on. With 0 = off, nothing burns",
            "Sizes 0 = 1.5, 1 = , 2 = x",
        ] {
            assert_eq!(said(help), "", "{help}");
        }
    }
}
