//! The keys that Skyrim uses itself, with those that the player changed in the game, and those of
//! ENB and ReShade.
use crate::{chords, ini, letters};
use atrium_plugins::archive;
use serde::Serialize;
use serde_json::Value;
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
    /// As for a setting: a number, or a text if others are held with it.
    key: Value,
    /// Without it, it is Skyrim.
    #[serde(skip_serializing_if = "Option::is_none")]
    by: Option<&'static str>,
}

/// Something that the player can do, with its keys on the keyboard and on the mouse.
struct Event {
    name: String,
    keys: [Vec<u32>; 2],
}

/// Without the map of the game there is nothing to say about Skyrim.
pub fn read(data: &Path, problems: &mut Vec<String>) -> Vec<Use> {
    let mut all: Vec<_> = events(data, problems).iter().flat_map(uses).collect();
    if let Some(game) = data.parent() {
        all.extend(of_enb(game));
        all.extend(of_reshade(game));
    }
    all
}

/// What `[INPUT]` of such a file has, if one of these DLLs is there too. Without it, nothing reads
/// the file.
fn inputs(game: &Path, file: &str, dlls: &[&str]) -> Vec<(String, String)> {
    if !dlls.iter().any(|dll| game.join(dll).is_file()) {
        return Vec::new();
    }
    let bytes = fs::read(game.join(file)).unwrap_or_default();
    let text = letters::read(&bytes).unwrap_or_default();
    let all = ini::entries(&text).into_iter();
    all.filter(|one| one.section.eq_ignore_ascii_case("INPUT"))
        .map(|one| (one.key.to_owned(), one.value.trim().to_owned()))
        .collect()
}

/// Each key is a number of Windows. The one that is held counts for some of them.
fn of_enb(game: &Path) -> Vec<Use> {
    let all = inputs(game, "enblocal.ini", &["d3d11.dll"]);
    // As in `123 // F12`.
    let number = |text: &str| {
        let end = text.find(|c: char| !c.is_ascii_digit());
        let digits = &text[..end.unwrap_or(text.len())];
        digits.parse().ok().and_then(chords::from_windows)
    };
    let held = all.iter().find(|(name, _)| name == "KeyCombination");
    let held = held.and_then(|(_, key)| number(key));
    let uses = all.iter().filter_map(|(name, key)| {
        let (title, with) = match &**name {
            "KeyUseEffect" => ("Turn it on or off", true),
            "KeyEditor" => ("Open its window", true),
            "KeyFPSLimit" => ("Limit the frame rate", true),
            "KeyBruteForce" => ("Brute force", true),
            "KeyShowFPS" => ("Show the frame rate", false),
            "KeyScreenshot" => ("Take a picture", false),
            "KeyFreeVRAM" => ("Free video memory", false),
            "KeyDepthOfField" | "KeyDof" => ("Depth of field", false),
            "KeyShowWireframe" => ("Show the wireframe", false),
            _ => return None,
        };
        let held = held.filter(|_| with);
        beside("ENB", title, held.as_slice(), number(key)?)
    });
    uses.collect()
}

/// Each is a number of Windows, and whether Ctrl, Shift and Alt are held.
fn of_reshade(game: &Path) -> Vec<Use> {
    let all = inputs(game, "ReShade.ini", &["dxgi.dll", "d3d11.dll"]);
    let uses = all.iter().filter_map(|(name, keys)| {
        let title = match &**name {
            "KeyOverlay" => "Open its window",
            "KeyEffects" => "Turn it on or off",
            "KeyScreenshot" => "Take a picture",
            "KeyNextPreset" => "Next preset",
            "KeyPreviousPreset" => "Previous preset",
            "KeyReload" => "Load its effects again",
            "KeyFPS" => "Show the frame rate",
            "KeyFrameTime" => "Show the frame time",
            _ => return None,
        };
        let mut keys = keys.split(',').map(|key| key.trim().parse::<i64>().ok());
        let key = chords::from_windows(keys.next()??)?;
        let held = [17, 16, 18].into_iter().zip(keys);
        let held = held.filter(|(_, on)| on.is_some_and(|on| on != 0));
        let held: Vec<_> = held
            .filter_map(|(key, _)| chords::from_windows(key))
            .collect();
        beside("ReShade", title, &held, key)
    });
    uses.collect()
}

fn beside(by: &'static str, title: &str, held: &[i64], key: i64) -> Option<Use> {
    let mut keys: Vec<_> = held
        .iter()
        .filter(|key| **key > 0)
        .map(i64::to_string)
        .collect();
    keys.push(key.to_string());
    (key > 0).then(|| Use {
        title: title.into(),
        key: match &keys[..] {
            [_] => key.into(),
            _ => keys.join("+").into(),
        },
        by: Some(by),
    })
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
        key: key.into(),
        by: None,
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
