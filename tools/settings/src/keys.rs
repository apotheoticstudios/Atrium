//! The keys that Skyrim uses itself, with those that the player changed in the game.
use atrium_plugins::archive;
use serde::Serialize;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

const FOLDER: &str = "Interface/Controls/PC";
const MAP: &str = "controlmap.txt";
const CUSTOM: &str = "ControlMap_Custom.txt";
/// Where the numbers of the mouse start for SKSE. It has eight buttons, and the wheel is two more.
const MOUSE: u32 = 256;
const NONE: u32 = 0xff;

#[derive(Serialize)]
pub struct Use {
    title: String,
    key: u32,
}

/// Something that the player can do, with its keys on the keyboard and on the mouse.
struct Event {
    name: String,
    keys: [Vec<u32>; 2],
}

/// Without the map of the game there is nothing to say.
pub fn read(data: &Path, problems: &mut Vec<String>) -> Vec<Use> {
    events(data, problems).iter().flat_map(uses).collect()
}

/// The first key on the keyboard for each thing that the player can do, by the name of the game in
/// lower case.
pub fn by_name(data: &Path) -> HashMap<String, u32> {
    let events = events(data, &mut Vec::new()).into_iter();
    let key = |event: Event| Some((event.name.to_lowercase(), *event.keys[0].first()?));
    events
        .filter_map(key)
        .filter(|(_, key)| *key < NONE)
        .collect()
}

fn events(data: &Path, problems: &mut Vec<String>) -> Vec<Event> {
    let mut events = map(data);
    if let Some(file) = custom(data)
        && !events.is_empty()
    {
        match fs::read(file).ok().and_then(|bytes| changes(&bytes)) {
            Some(changes) => {
                for (device, event, key) in changes {
                    if let Some(event) = events.get_mut(event) {
                        event.keys[device] = vec![key];
                    }
                }
            }
            None => problems.push(format!(
                "{CUSTOM}: It is not in the form that Skyrim writes."
            )),
        }
    }
    events
}

fn uses(event: &Event) -> impl Iterator<Item = Use> {
    let [board, mouse] = &event.keys;
    let board = board.iter().copied().filter(|key| (1..NONE).contains(key));
    let mouse = mouse.iter().filter(|key| **key < 10).map(|key| MOUSE + key);
    board.chain(mouse).map(|key| Use {
        title: title(&event.name),
        key,
    })
}

/// Names that nobody would understand who only plays.
fn title(name: &str) -> String {
    match name {
        "Tween Menu" => "Menu".into(),
        "Toggle POV" => "Change view".into(),
        "Quick Stats" => "Skills".into(),
        _ => match name.strip_prefix("Hotkey") {
            Some(number) => format!("Hotkey {number}"),
            None => name.trim_start_matches("Quick ").into(),
        },
    }
}

/// shortcut: a map in the archive of a mod is not found. Look at all archives if a mod has one.
fn map(data: &Path) -> Vec<Event> {
    let bytes = fs::read(data.join(FOLDER).join(MAP)).unwrap_or_else(|_| {
        let archive = data.join("Skyrim - Interface.bsa");
        let found = archive::read(&archive, r"interface\controls\pc", |name| name == MAP);
        found.into_iter().next().unwrap_or_default().1
    });
    // Only what counts while playing, which comes first. Menus have their own keys below.
    let text = String::from_utf8_lossy(&bytes);
    let lines = text.lines().map(str::trim);
    let lines = lines.filter(|line| !line.starts_with("//"));
    let lines = lines.skip_while(|line| line.is_empty());
    lines
        .take_while(|line| !line.is_empty())
        .map(|line| {
            let mut fields = line.split('\t').filter(|field| !field.is_empty());
            let mut next = || fields.next().unwrap_or_default().trim();
            let name = next().to_owned();
            let keys = [next(), next()].map(|keys| keys.split(',').filter_map(number).collect());
            Event { name, keys }
        })
        .collect()
}

/// Two keys at once, such as `0x1d+0xb7`, are none of both.
fn number(text: &str) -> Option<u32> {
    let text = text.trim().to_lowercase();
    u32::from_str_radix(text.strip_prefix("0x")?, 16).ok()
}

/// A file in Data goes before the one that the game writes beside its program.
fn custom(data: &Path) -> Option<PathBuf> {
    let files = [data.join(CUSTOM), data.parent()?.join(CUSTOM)];
    files.into_iter().find(|file| file.is_file())
}

/// The device, the place of the event in the map, and its key. There are three blocks: keyboard,
/// mouse and controller. Each starts with a 2 and its own length, then 5 bytes for each event.
fn changes(mut bytes: &[u8]) -> Option<Vec<(usize, usize, u32)>> {
    let mut all = Vec::new();
    for device in 0..3 {
        let length = match *bytes {
            [2, high, low, ..] => usize::from(u16::from_be_bytes([high, low])),
            _ => return None,
        };
        let block = bytes.get(3..length)?;
        let (events, rest) = block.as_chunks::<5>();
        if !rest.is_empty() {
            return None;
        }
        if device < 2 {
            all.extend(events.iter().map(|&[event, a, b, c, d]| {
                (device, event.into(), u32::from_be_bytes([a, b, c, d]))
            }));
        }
        bytes = &bytes[length..];
    }
    bytes.is_empty().then_some(all)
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
        _ => WINDOWS.iter().find_map(of),
    }
}
