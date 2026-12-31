//! Translations, so that "$Font Size" gets the text that the game shows.
use atrium_plugins::archive;
use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::{fs, io};

/// Every mod has texts in this one, and only some have others.
const ENGLISH: &str = "english";

/// The texts of each plugin.
#[derive(Default)]
pub struct Texts(BTreeMap<String, HashMap<String, String>>);

impl Texts {
    /// A text that is not there in this language is in English. The game shows its key then.
    pub fn read(data: &Path, language: Option<&str>) -> io::Result<Self> {
        let mut ends = vec![format!("_{ENGLISH}.txt")];
        let language = language.map(str::to_lowercase);
        ends.extend(language.map(|language| format!("_{language}.txt")));
        let mut all = vec![BTreeMap::new(); ends.len()];
        let mut add = |name: &str, bytes: &[u8]| {
            for (end, all) in ends.iter().zip(&mut all) {
                if let Some(plugin) = name.strip_suffix(end) {
                    all.insert(plugin.to_owned(), parse(bytes));
                }
            }
        };
        let is_wanted = |name: &str| ends.iter().any(|end| name.ends_with(end));
        // The game takes loose files before those in archives, so they come last and replace them.
        // shortcut: two archives with texts for the same plugin go by name, not by load order.
        for file in crate::entries(data)? {
            if file
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("bsa"))
            {
                for (name, bytes) in archive::read(&file, r"interface\translations", is_wanted) {
                    add(&name, &bytes);
                }
            }
        }
        for file in crate::entries(&data.join("Interface").join("Translations"))? {
            let name = file
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_lowercase();
            if is_wanted(&name) {
                add(&name, &fs::read(&file)?);
            }
        }
        let mut texts: BTreeMap<String, HashMap<_, _>> = BTreeMap::new();
        for (plugin, own) in all.into_iter().flatten() {
            texts.entry(plugin).or_default().extend(own);
        }
        Ok(Self(texts))
    }

    /// `$Size{$Big}` is the text of `$Size{}` with the text of `$Big` in it.
    pub fn translate(&self, plugin: &str, text: &str) -> String {
        if !text.starts_with('$') {
            // As in `<font color='#ffcc66'>$Name</font>`.
            if let Some((tag, rest)) = text.split_once(">$") {
                let (key, after) = rest.split_at(rest.find('<').unwrap_or(rest.len()));
                let text = self.translate(plugin, &format!("${key}"));
                return format!("{tag}>{text}{after}");
            }
            // As in `{$Up}/{$Down}`.
            return match text.split_once("{$") {
                Some((before, rest)) if let Some((key, after)) = rest.split_once('}') => {
                    let text = self.translate(plugin, &format!("${key}"));
                    format!("{before}{text}{}", self.translate(plugin, after))
                }
                _ => text.to_owned(),
            };
        }
        let (mut key, mut inner) = (String::new(), Vec::new());
        let (mut depth, mut start) = (0, 0);
        for (at, c) in text.char_indices() {
            if c == '}' && depth > 0 {
                depth -= 1;
                if depth == 0 {
                    inner.push(self.translate(plugin, &text[start..at]));
                }
            }
            if depth == 0 {
                key.push(c);
            }
            if c == '{' {
                depth += 1;
                if depth == 1 {
                    start = at + 1;
                }
            }
        }
        let key = key.to_lowercase();
        // The game has one list for all plugins, so mods use the texts of SkyUI as well.
        let own = self.0.get(&plugin.to_lowercase());
        match own
            .into_iter()
            .chain(self.0.values())
            .find_map(|texts| texts.get(&key))
        {
            Some(found) => inner
                .iter()
                .fold(found.clone(), |all, one| all.replacen("{}", one, 1)),
            None => text[1..].to_owned(),
        }
    }
}

/// The form of a number, such as `{0} seconds`. Nothing if only the game knows it.
pub fn format(text: &str, shown: &str) -> String {
    // The place for the number can be lost when it is translated.
    let mut both = [shown, text].into_iter();
    let found = both.find(|format| format.contains('{'));
    found.unwrap_or_default().trim_start_matches('$').into()
}

/// Whether this is still the name of a text that no file has.
pub fn is_unknown(text: &str, translated: &str) -> bool {
    text.strip_prefix('$') == Some(translated) && !translated.contains(' ')
}

/// The game only takes UTF-16 with a mark at the start. Each line is a key, a tab and a text.
fn parse(bytes: &[u8]) -> HashMap<String, String> {
    let Some(bytes) = bytes.strip_prefix(&[0xff, 0xfe]) else {
        return HashMap::new();
    };
    let units: Vec<_> = bytes
        .as_chunks()
        .0
        .iter()
        .map(|&unit| u16::from_le_bytes(unit))
        .collect();
    let text = String::from_utf16_lossy(&units);
    let pairs = text
        .lines()
        .filter_map(|line| line.trim_start().split_once('\t'));
    // The game writes these two letters as a new line.
    let shown = |text: &str| text.trim().replace("\\n", "\n");
    pairs
        .map(|(key, text)| (key.trim_end().to_lowercase(), shown(text)))
        .collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_text_can_have_others_in_it() {
        let own = [("$up", "Up"), ("$size{}", "Size {}"), ("$big", "big")];
        let own = own.map(|(key, text)| (key.to_owned(), text.to_owned()));
        let all = super::Texts([("lamp".to_owned(), own.into())].into());
        for (text, expected) in [
            ("$Size{$Big}", "Size big"),
            ("{$Up}/{$Gone} now", "Up/Gone now"),
            ("{0} up", "{0} up"),
            ("{$Up", "{$Up"),
            (
                "<font color='#ffcc66'>$Up</font>",
                "<font color='#ffcc66'>Up</font>",
            ),
            ("<b>$Gone", "<b>Gone"),
        ] {
            assert_eq!(all.translate("Lamp", text), expected);
        }
    }

    #[test]
    fn a_text_can_have_more_lines() {
        let units = "\u{feff}$Up \tUp\\nand down \r\n$Big\tbig".encode_utf16();
        let all = super::parse(&units.flat_map(u16::to_le_bytes).collect::<Vec<_>>());
        assert_eq!((&*all["$up"], &*all["$big"]), ("Up\nand down", "big"));
    }

    #[test]
    fn a_format_keeps_the_place_for_its_number() {
        for (text, shown, expected) in [
            ("$Drops", "{0} drops", "{0} drops"),
            ("${0} Seconds", " Seconds", "{0} Seconds"),
            ("{1}x", "{1}x", "{1}x"),
            ("$Gone", "Gone", ""),
        ] {
            assert_eq!(super::format(text, shown), expected);
        }
    }
}
