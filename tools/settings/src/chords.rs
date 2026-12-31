//! How files write down a key, and those that are held with it. Here, a key is its number for SKSE,
//! and `42+47` is V while the left Shift is held.
use crate::comments::code;
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Form {
    /// One number.
    One,
    /// `0x2A+0x2F`
    Plus,
    /// `17, 16, 123`
    Comma,
    /// `[16, 35]` in JSON, and one number for one key.
    List,
    /// `F1`
    Name,
    /// `RCtrl+N`
    Names,
}

/// The names in the library CLibUtil for keys, from this one on. Many plugins use it. It does not care
/// about large letters and spaces. Read from its `hotkeys.hpp` (MIT) on 2026-12-31.
const OF_CLIB: [(i64, &str); 9] = [
    (
        1,
        "Esc 1 2 3 4 5 6 7 8 9 0 - = Backspace Tab Q W E R T Y U I O P [ ] Enter Ctrl A S D F G H J K L \
         ; ' ` Shift \\ Z X C V B N M , . / RShift Num* Alt Space CapsLock F1 F2 F3 F4 F5 F6 F7 F8 F9 \
         F10 NumLock ScrollLock Num7 Num8 Num9 Num- Num4 Num5 Num6 Num+ Num1 Num2 Num3 Num0 NumDel",
    ),
    (87, "F11 F12"),
    (156, "NumEnter RCtrl"),
    (181, "Num/"),
    (183, "PrintScreen RAlt"),
    (199, "Home Up PageUp"),
    (203, "Left"),
    (205, "Right"),
    (207, "End Down PageDown Insert Delete"),
];
/// The same for the mouse, its wheel and the controller, from 256 on.
const BUTTONS: &str = "LeftMouseButton RightMouseButton MiddleMouseButton Mouse3 Mouse4 Mouse5 Mouse6 Mouse7 \
    MouseWheelUp MouseWheelDown DPadUp DPadDown DPadLeft DPadRight Start Back LThumb RThumb LShoulder \
    RShoulder GamepadA GamepadB GamepadX GamepadY LTrigger RTrigger";
/// Other names there for the same keys.
const ALSO: [(&str, i64); 17] = [
    ("control", 29),
    ("rightshift", 54),
    ("numplus", 78),
    ("rcontrol", 157),
    ("rightctrl", 157),
    ("rightcontrol", 157),
    ("printscrn", 183),
    ("rightalt", 184),
    ("ins", 210),
    ("del", 211),
    ("lmb", 256),
    ("rmb", 257),
    ("mmb", 258),
    ("scrollwheelup", 264),
    ("scrollwheeldown", 265),
    ("lbumper", 274),
    ("rbumper", 275),
];

fn of_clib() -> impl Iterator<Item = (i64, &'static str)> {
    let all = OF_CLIB.into_iter().chain([(256, BUTTONS)]);
    all.flat_map(|(first, names)| (first..).zip(names.split(' ')))
}

/// The keys of `RCtrl + N`.
fn all_named(text: &str) -> Option<Vec<i64>> {
    let text = text
        .to_lowercase()
        .replace(' ', "")
        .replace("num+", "numplus");
    let key = |name: &str| {
        let mut all = of_clib();
        let key = all.find(|(_, own)| own.eq_ignore_ascii_case(name));
        let also = || ALSO.iter().find(|(own, _)| *own == name).copied();
        key.map(|(key, _)| key)
            .or_else(|| also().map(|(_, key)| key))
    };
    text.split('+').map(key).collect()
}

/// Whether a text is one or more names of keys, with Shift, Ctrl or Alt for one of them. Then it is
/// nothing else, whatever the name of its setting is.
pub fn is_press(text: &str) -> bool {
    all_named(text).is_some_and(|keys| {
        keys.len() > 1 && held(keys[0]).is_some() && keys.iter().any(|key| held(*key).is_none())
    })
}

/// Keys whose names are words. Those of F1 to F12 are below. If a key has two, the first one is
/// written.
const NAMES: [(&str, i64); 17] = [
    ("escape", 1),
    ("esc", 1),
    ("backspace", 14),
    ("tab", 15),
    ("enter", 28),
    ("return", 28),
    ("spacebar", 57),
    ("space", 57),
    ("capslock", 58),
    ("numlock", 69),
    ("pause", 197),
    ("home", 199),
    ("end", 207),
    ("insert", 210),
    ("ins", 210),
    ("delete", 211),
    ("del", 211),
];

/// The key with this name. A single letter is one too.
pub fn named(word: &str) -> Option<i64> {
    let small = word.to_lowercase();
    if let Some(at) = small.strip_prefix('f').and_then(|at| at.parse().ok()) {
        return match at {
            1..=10 => Some(58 + at),
            11 | 12 => Some(76 + at),
            _ => None,
        };
    }
    match small.as_bytes() {
        [sign] if sign.is_ascii_alphanumeric() => {
            from_windows(i64::from(sign.to_ascii_uppercase()))
        }
        _ => NAMES
            .iter()
            .find(|(name, _)| *name == small)
            .map(|(_, key)| *key),
    }
}

fn name_of(key: i64) -> Option<String> {
    let all = NAMES.iter().map(|(name, _)| (*name).to_owned());
    let numbered = (1..=12).map(|at| format!("f{at}"));
    let signs = ('a'..='z').chain('0'..='9').map(String::from);
    let mut all = all.chain(numbered).chain(signs);
    all.find(|name| named(name) == Some(key))
        .map(|name| name.to_uppercase())
}

/// Shift, Ctrl, Alt or the key of Windows, and the number that Windows has for either of the two.
fn held(key: i64) -> Option<i64> {
    match key {
        42 | 54 => Some(16),
        29 | 157 => Some(17),
        56 | 184 => Some(18),
        219 => Some(91),
        220 => Some(92),
        _ => None,
    }
}

/// The key that this name of a setting or of a value stands for, if it is one to hold.
pub fn holds(name: &str) -> Option<i64> {
    let name = name.to_lowercase();
    let mut words: Vec<_> = name.split_whitespace().collect();
    let is_right = words.first() == Some(&"right");
    words.retain(|word| !["left", "right", "key"].contains(word));
    let both = match words[..] {
        ["shift"] => [42, 54],
        ["ctrl" | "control"] => [29, 157],
        ["alt"] => [56, 184],
        ["win" | "windows"] => [219, 220],
        _ => return None,
    };
    Some(both[usize::from(is_right)])
}

/// One value for keys that are pressed together. The one that is not held comes last.
pub fn together(keys: &[i64]) -> Value {
    let mut keys: Vec<_> = keys.iter().copied().filter(|key| *key > 0).collect();
    keys.sort_by_key(|key| held(*key).is_none());
    match keys[..] {
        [] => 0.into(),
        [key] => key.into(),
        _ => {
            let keys: Vec<_> = keys.iter().map(i64::to_string).collect();
            keys.join("+").into()
        }
    }
}

/// The same for the names of keys in a file that has names, where `5` and `-` are some too.
pub fn by_name(text: &str, form: Form) -> Option<Value> {
    match form {
        Form::Names => all_named(text).map(|keys| together(&keys)),
        Form::Name => named(text).map(Value::from),
        _ => None,
    }
}

/// What a text in a file says, if it is one or more keys. `help` is its explanation.
pub fn read(text: &str, help: &str, windows: bool) -> Option<(Form, Value)> {
    let is_combination = help.to_lowercase().contains("combination");
    let own = |key: i64| {
        if windows {
            from_windows(key)
        } else {
            Some(key)
        }
    };
    let number = |text: &str| code(text).or_else(|| text.parse().ok());
    if number(text).is_none()
        && (text.contains('+') || text.to_uppercase() != text)
        && let Some(keys) = all_named(text)
    {
        return Some((Form::Names, together(&keys)));
    }
    let split = |sign| {
        let parts = text.split(sign).map(str::trim);
        let keys: Option<Vec<_>> = parts.map(|part| number(part).and_then(own)).collect();
        keys.filter(|keys| keys.iter().all(|key| (0..=281).contains(key)))
    };
    let form = match text {
        _ if text.contains('+') && !text.starts_with('+') => Form::Plus,
        _ if text.contains(',') && windows => Form::Comma,
        _ if is_combination && help.contains('+') => Form::Plus,
        _ if is_combination && windows => Form::Comma,
        "NONE" => return Some((Form::Name, 0.into())),
        _ if text.to_uppercase() != text => return None,
        _ => return Some((Form::Name, named(text)?.into())),
    };
    let keys = match form {
        _ if text.is_empty() => Vec::new(),
        Form::Plus => split('+')?,
        _ => split(',')?,
    };
    Some((form, together(&keys)))
}

/// `42+47` as the file has it.
pub fn write(input: &str, form: Form, windows: bool) -> Result<String, String> {
    let keys: Result<Vec<i64>, _> = input.split('+').map(str::parse).collect();
    let keys = match keys.as_deref() {
        // Both are no key, and some mods only know one of them.
        Ok([none @ (-1 | 0)]) => {
            return Ok(match form {
                Form::One if !windows => none.to_string(),
                Form::One | Form::Comma | Form::List => "0".into(),
                Form::Plus | Form::Names => String::new(),
                Form::Name => "NONE".into(),
            });
        }
        // Keyboard, mouse and controller.
        Ok(keys) if keys.iter().all(|key| (1..=281).contains(key)) => keys,
        _ => return Err("a key, or -1 for none".into()),
    };
    if keys.len() > 1 && matches!(form, Form::One | Form::Name) {
        return Err("one key".into());
    }
    let number = |key: &i64| {
        if !windows {
            return Ok(*key);
        }
        let either = held(*key).filter(|_| keys.len() > 1);
        let own = either.or(windows_of(*key).map(i64::from));
        own.ok_or("a key of the keyboard".to_owned())
    };
    if form == Form::Name {
        return name_of(keys[0]).ok_or("a letter, a digit, or a key such as F1 or Home".into());
    }
    if form == Form::Names {
        let name = |key: &i64| of_clib().find(|(own, _)| own == key).map(|(_, name)| name);
        let names: Option<Vec<_>> = keys.iter().map(name).collect();
        return names
            .map(|names| names.join("+"))
            .ok_or("a key with a name".into());
    }
    let numbers: Vec<_> = keys.iter().map(number).collect::<Result<_, _>>()?;
    let texts = numbers.iter().map(|number| match form {
        Form::Plus => format!("0x{number:02X}"),
        _ => number.to_string(),
    });
    let texts: Vec<_> = texts.collect();
    Ok(match form {
        Form::Plus => texts.join("+"),
        Form::List if texts.len() > 1 => format!("[{}]", texts.join(", ")),
        _ => texts.join(", "),
    })
}

/// The numbers of Windows for keys, from this one of SKSE on. Those of SKSE say where a key is, and
/// those of Windows what is on it.
///
/// shortcut: as on an English keyboard. On others, some letters and signs are somewhere else.
const WINDOWS: [(i64, &[u8]); 15] = [
    (1, b"\x1b1234567890\xbd\xbb"),
    (14, b"\x08\x09QWERTYUIOP\xdb\xdd"),
    (28, b"\x0d\xa2ASDFGHJKL\xba\xde\xc0"),
    (42, b"\xa0\xdcZXCVBNM\xbc\xbe\xbf\xa1"),
    (
        55,
        b"\x6a\xa4\x20\x14\x70\x71\x72\x73\x74\x75\x76\x77\x78\x79\x90\x91",
    ),
    (71, b"\x67\x68\x69\x6d\x64\x65\x66\x6b\x61\x62\x63\x60\x6e"),
    (86, b"\xe2\x7a\x7b"),
    (157, b"\xa3"),
    (181, b"\x6f"),
    (183, b"\x2c\xa5"),
    (197, b"\x13"),
    (199, b"\x24\x26\x21"),
    (203, b"\x25"),
    (205, b"\x27"),
    (207, b"\x23\x28\x22\x2d\x2e"),
];

pub fn windows_of(key: i64) -> Option<u8> {
    WINDOWS.iter().find_map(|(first, keys)| {
        let at = usize::try_from(key - first).ok()?;
        keys.get(at).copied()
    })
}

/// The number of SKSE for one of Windows. 0 and -1 are no key for both.
pub fn from_windows(key: i64) -> Option<i64> {
    let of = |(first, keys): &(i64, &[u8])| {
        let at = keys.iter().position(|own| i64::from(*own) == key)?;
        Some(first + at as i64)
    };
    match key {
        -1 | 0 => Some(key),
        // Shift, Ctrl and Alt, whichever of the two.
        16 => Some(42),
        17 => Some(29),
        18 => Some(56),
        _ => WINDOWS.iter().find_map(of),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn keys_are_read_and_written_in_the_form_of_their_file() {
        let many = "Can be a combination separated by '+'";
        for (text, help, windows, form, value) in [
            ("0x2A+0x2F", "", false, Form::Plus, json!("42+47")),
            ("0x2F", many, false, Form::Plus, json!(47)),
            ("", many, false, Form::Plus, json!(0)),
            ("17, 16, 123", "", true, Form::Comma, json!("29+42+88")),
            ("123", "A combination", true, Form::Comma, json!(88)),
            ("0", "A combination", true, Form::Comma, json!(0)),
            ("F1", "", false, Form::Name, json!(59)),
            ("HOME", "", false, Form::Name, json!(199)),
            ("K", "", false, Form::Name, json!(37)),
            ("NONE", "", false, Form::Name, json!(0)),
            (
                "RCtrl+RShift+Backspace",
                "",
                false,
                Form::Names,
                json!("157+54+14"),
            ),
            ("Shift+Num+", "", false, Form::Names, json!("42+78")),
            (
                "Ctrl+LeftMouseButton",
                "",
                false,
                Form::Names,
                json!("29+256"),
            ),
            ("Insert", "", false, Form::Names, json!(210)),
        ] {
            assert_eq!(read(text, help, windows), Some((form, value.clone())));
            let input = value.as_str().map_or(value.to_string(), str::to_owned);
            assert_eq!(write(&input, form, windows).as_deref(), Ok(text));
        }
        assert_eq!(read("0x2F+0x2A", "", false), read("0x2A+0x2F", "", false));
        assert_eq!(
            read("rctrl + l", "", false),
            read("RightControl+L", "", false)
        );
        assert_eq!(write("0", Form::Names, false).as_deref(), Ok(""));
        // The library counts them itself, so a name at the wrong place would be another key.
        let names = [
            "F10", "NumDel", "F12", "RCtrl", "RAlt", "Delete", "RTrigger",
        ];
        let keys = names.map(|name| all_named(name).unwrap()[0]);
        assert_eq!(keys, [68, 83, 88, 157, 184, 211, 281]);
        for (text, is) in [
            ("RCtrl + L", true),
            ("A+B", false),
            ("Shift", false),
            ("Shift+Alt", false),
        ] {
            assert_eq!(is_press(text), is, "{text}");
        }
        for text in [
            "+5",
            "a+some",
            "Some words",
            "1, 2",
            "LB",
            "",
            "0x2A+0xFFFF",
        ] {
            assert_eq!(read(text, "", false), None, "{text}");
        }
        for (input, form, expected) in [
            ("42+207", Form::List, Ok("[16, 35]")),
            ("207", Form::List, Ok("35")),
            ("42", Form::List, Ok("160")),
            ("-1", Form::List, Ok("0")),
            ("270", Form::List, Err("a key of the keyboard")),
            ("42+47", Form::One, Err("one key")),
            ("282", Form::One, Err("a key, or -1 for none")),
            ("42+0", Form::Plus, Err("a key, or -1 for none")),
            ("", Form::Plus, Err("a key, or -1 for none")),
            (
                "51",
                Form::Name,
                Err("a letter, a digit, or a key such as F1 or Home"),
            ),
        ] {
            let result = write(input, form, true);
            assert_eq!(result.as_deref().map_err(|e| &**e), expected, "{input}");
        }
    }
}
