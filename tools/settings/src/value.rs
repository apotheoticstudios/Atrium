//! Turns the text of a file into a value and back. The first letter of a name says the type.
use crate::chords::{self, Form};
use serde::Serialize;
use serde_json::Value;

#[derive(Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Kind {
    Toggle,
    Slider {
        min: Option<f64>,
        max: Option<f64>,
        step: Option<f64>,
        /// What each of them means, if the explanation says it.
        #[serde(skip_serializing_if = "Vec::is_empty")]
        names: Vec<(i64, String)>,
    },
    /// The value is a place in the list, from 0, or the text itself if the name starts with "s".
    List {
        options: Vec<String>,
        /// What the game shows for each of them.
        labels: Vec<String>,
        /// The game has no list there. A press shows the next one.
        #[serde(skip)]
        turns: bool,
    },
    Color,
    /// From a file that says no limits.
    Number {
        whole: bool,
        /// What some of them mean, if the explanation says it. Others can be possible too.
        #[serde(skip_serializing_if = "Vec::is_empty")]
        names: Vec<(i64, String)>,
        /// Between which it should be, if the explanation says it. Others are not refused.
        #[serde(skip_serializing_if = "Option::is_none")]
        limits: Option<Limits>,
    },
    /// A key code of SKSE, or several as in `42+47`.
    Key {
        /// The file has the number of Windows for it.
        #[serde(skip)]
        windows: bool,
        #[serde(skip)]
        form: Form,
        /// Others can be held with it.
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        combo: bool,
    },
    Text,
    /// The game only shows it, or it is a button there.
    Shown,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Limits {
    pub min: f64,
    pub max: f64,
    pub step: f64,
}

impl Kind {
    pub const KEY: Self = Self::key(false, Form::One);

    pub const fn key(windows: bool, form: Form) -> Self {
        Self::Key {
            windows,
            form,
            combo: !matches!(form, Form::One | Form::Name),
        }
    }

    pub fn number(whole: bool) -> Self {
        Self::Number {
            whole,
            names: Vec::new(),
            limits: None,
        }
    }
}

/// Names of other types are not kept in files.
pub fn has_type(name: &str) -> bool {
    name.starts_with(['b', 'i', 'u', 'f', 'r', 's', 'S'])
}

fn is_text(name: &str) -> bool {
    name.starts_with(['s', 'S'])
}

/// What the game makes of a text. "true" is off, for example, because it only takes numbers.
pub fn read(kind: &Kind, name: &str, text: &str) -> Value {
    if is_text(name) {
        return text.into();
    }
    if name.starts_with('r') {
        let mut parts = text.split(',').map(|part| number(part, false) as u8);
        let mut part = || parts.next().unwrap_or_default();
        return format!("#{:02x}{:02x}{:02x}", part(), part(), part()).into();
    }
    let number = number(text, name.starts_with('f'));
    match kind {
        Kind::Toggle => (number != 0.0).into(),
        Kind::Color => format!("#{:06x}", number as i64 & 0xff_ffff).into(),
        _ if name.starts_with('f') => number.into(),
        _ => (number as i64).into(),
    }
}

/// The number at the start of a text, or 0.
fn number(text: &str, float: bool) -> f64 {
    let text = text.trim_start();
    let part = |c: char| c.is_ascii_digit() || "+-".contains(c) || float && ".eE".contains(c);
    let end = text.find(|c| !part(c)).unwrap_or(text.len());
    (1..=end)
        .rev()
        .find_map(|end| text[..end].parse().ok())
        .unwrap_or_default()
}

/// The text for the file, or what a value has to be.
pub fn write(kind: &Kind, name: &str, input: &str) -> Result<String, String> {
    let whole = |min: i64, max: i64| {
        let number = input
            .parse::<i64>()
            .ok()
            .filter(|n| (min..=max).contains(n));
        number
            .map(|n| n.to_string())
            .ok_or(format!("a whole number from {min} to {max}"))
    };
    match kind {
        Kind::Toggle => match input {
            "true" => Ok("1".into()),
            "false" => Ok("0".into()),
            _ => Err("true or false".into()),
        },
        Kind::Color => {
            // Only files of plugins have two more digits.
            let is_long = |hex: &str| name.is_empty() && hex.len() == 8;
            let hex = input.strip_prefix('#');
            let hex = hex.filter(|hex| hex.len() == 6 || is_long(hex));
            let hex = hex.filter(|hex| hex.bytes().all(|b| b.is_ascii_hexdigit()));
            let color = hex.and_then(|hex| u32::from_str_radix(hex, 16).ok());
            let color = color.ok_or("a colour such as #ff8000")?;
            let [_, red, green, blue] = color.to_be_bytes();
            let parts = name.starts_with('r');
            Ok(if parts {
                format!("{red},{green},{blue}")
            } else {
                color.to_string()
            })
        }
        // A script can fill the list in the game. Then it is empty here, and anything goes.
        Kind::List { options, .. } if is_text(name) => {
            let known = options.is_empty() || options.iter().any(|option| option == input);
            if known {
                Ok(input.into())
            } else {
                Err(format!("one of: {}", options.join(", ")))
            }
        }
        Kind::List { options, .. } if options.is_empty() => whole(0, i32::MAX.into()),
        Kind::List { options, .. } => whole(0, options.len() as i64 - 1),
        Kind::Number { whole: true, .. } => {
            let number = input.parse::<i64>().map(|n| n.to_string());
            number.map_err(|_| "a whole number".into())
        }
        Kind::Number { whole: false, .. } => {
            let number = input.parse::<f64>().ok().filter(|n| n.is_finite());
            number.map(|n| n.to_string()).ok_or("a number".into())
        }
        Kind::Key { windows, form, .. } => chords::write(input, *form, *windows),
        Kind::Text => Ok(input.into()),
        Kind::Shown => Err("left as it is".into()),
        Kind::Slider { min, max, .. } => {
            let low = if name.starts_with('u') {
                0.0
            } else {
                f64::from(i32::MIN)
            };
            let (min, max) = (min.unwrap_or(low), max.unwrap_or(i32::MAX.into()));
            let float = name.starts_with('f');
            let number = input
                .parse::<f64>()
                .ok()
                .filter(|n| (min..=max).contains(n));
            let number = number.filter(|n| float || n.fract() == 0.0);
            let what = if float { "a number" } else { "a whole number" };
            number
                .map(|n| n.to_string())
                .ok_or(format!("{what} from {min} to {max}"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const SLIDER: Kind = Kind::Slider {
        min: Some(0.5),
        max: Some(10.0),
        step: None,
        names: Vec::new(),
    };

    #[test]
    fn reads_what_the_game_would_read() {
        for (kind, name, text, value) in [
            (Kind::Toggle, "bOn", "1", json!(true)),
            (Kind::Toggle, "bOn", "true", json!(false)),
            (Kind::Toggle, "iOn", "2", json!(true)),
            (SLIDER, "fSize", "1.500000", json!(1.5)),
            (SLIDER, "fSize", "-.5e1f ; old", json!(-5.0)),
            (SLIDER, "iSize", "7.9", json!(7)),
            (SLIDER, "iSize", "big", json!(0)),
            (Kind::Color, "rGlow", "255, 128,0", json!("#ff8000")),
            (Kind::Color, "iGlow", "16744448", json!("#ff8000")),
            (Kind::Text, "sName", "a = b", json!("a = b")),
        ] {
            assert_eq!(read(&kind, name, text), value, "{name}={text}");
        }
    }

    #[test]
    fn writes_only_what_fits() {
        let list = |options: &[&str]| Kind::List {
            options: options.iter().map(|&o| o.into()).collect(),
            labels: Vec::new(),
            turns: false,
        };
        for (kind, name, input, text) in [
            (Kind::Toggle, "bOn", "true", Some("1")),
            (Kind::Toggle, "bOn", "yes", None),
            (SLIDER, "fSize", "2.50", Some("2.5")),
            (SLIDER, "fSize", "0.4", None),
            (SLIDER, "fSize", "NaN", None),
            (SLIDER, "iSize", "3", Some("3")),
            (SLIDER, "iSize", "3.5", None),
            (Kind::Color, "rGlow", "#FF8000", Some("255,128,0")),
            (Kind::Color, "iGlow", "#ff8000", Some("16744448")),
            (Kind::Color, "iGlow", "#+f8000", None),
            (Kind::KEY, "iKey", "-1", Some("-1")),
            (Kind::KEY, "iKey", "282", None),
            (list(&["A", "B"]), "iPick", "1", Some("1")),
            (list(&["A", "B"]), "iPick", "2", None),
            (list(&["A", "B"]), "sPick", "B", Some("B")),
            (list(&["A", "B"]), "sPick", "C", None),
            (list(&[]), "sPick", "C", Some("C")),
        ] {
            assert_eq!(
                write(&kind, name, input).ok().as_deref(),
                text,
                "{name}={input}"
            );
        }
    }
}
