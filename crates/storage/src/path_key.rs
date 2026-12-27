use unicode_normalization::UnicodeNormalization;

const MAX_COMPONENTS: usize = 64;
const MAX_PATH_UNITS: usize = 1024;
const MAX_COMPONENT_UNITS: usize = 255;

/// Validates a ZIP entry name without touching the filesystem. Returns the
/// display path (`/` separators, original casing) and a comparison key that
/// may merge more names than Windows does, but is meant never to merge fewer.
pub(crate) fn check_path(raw: &str, directory: bool) -> Option<(String, String)> {
    let unified = raw.replace('\\', "/");
    let path = match unified.strip_suffix('/') {
        Some(trimmed) if directory => trimmed,
        _ => unified.as_str(),
    };
    if path.encode_utf16().count() > MAX_PATH_UNITS || path.chars().any(is_disguise) {
        return None;
    }

    // Absolute, UNC and duplicate-separator paths all yield an empty component.
    let mut keys = Vec::new();
    for part in path.split('/') {
        let key = component_key(part);
        // Check both forms: NFKC can reveal unsafe characters or compose them away.
        if keys.len() == MAX_COMPONENTS
            || part.encode_utf16().count() > MAX_COMPONENT_UNITS
            || !is_safe_component(part)
            || !is_safe_component(&key)
        {
            return None;
        }
        keys.push(key);
    }
    Some((path.to_string(), keys.join("/")))
}

/// The usual spelling of a path that Windows resolved to a form like `\\?\C:\Games`. Only for
/// showing it and for starting a program, since the long form is what gets stored and compared.
pub(crate) fn plain_path(path: &str) -> String {
    if let Some(share) = path.strip_prefix(r"\\?\UNC\") {
        return format!(r"\\{share}");
    }
    match path.strip_prefix(r"\\?\") {
        Some(plain) if plain.get(1..3) == Some(r":\") => plain.to_owned(),
        _ => path.to_owned(),
    }
}

/// Lower, upper, lower approximates case folding, so sigma and sharp s variants match.
fn component_key(part: &str) -> String {
    // The same result for plain names, which nearly all are, in a fraction of the time.
    if part.is_ascii() {
        return part.to_ascii_lowercase();
    }
    part.nfkc()
        .flat_map(char::to_lowercase)
        .flat_map(char::to_uppercase)
        .flat_map(char::to_lowercase)
        .nfkc()
        .collect()
}

/// The trailing dot rule also covers `.` and `..`.
fn is_safe_component(part: &str) -> bool {
    !part.is_empty()
        && !part.ends_with(|c: char| c == '.' || c.is_whitespace())
        && !part.chars().any(is_forbidden)
        && !is_device_name(part)
        && !is_short_alias(part)
}

fn is_forbidden(c: char) -> bool {
    c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*')
}

/// Separator and colon lookalikes that survive NFKC, plus invisible and bidi characters.
fn is_disguise(c: char) -> bool {
    matches!(c,
        '\u{2044}' | '\u{2215}' | '\u{2216}' | '\u{2236}' | '\u{29F5}' | '\u{29F8}' | '\u{29F9}'
        | '\u{A789}' | '\u{00AD}' | '\u{034F}' | '\u{061C}' | '\u{115F}' | '\u{1160}'
        | '\u{17B4}' | '\u{17B5}' | '\u{180B}'..='\u{180F}' | '\u{200B}'..='\u{200F}'
        | '\u{2028}'..='\u{202E}' | '\u{2060}'..='\u{206F}' | '\u{3164}'
        | '\u{FE00}'..='\u{FE0F}' | '\u{FEFF}' | '\u{FFA0}' | '\u{FFF0}'..='\u{FFFF}'
        | '\u{1BCA0}'..='\u{1BCA3}' | '\u{1D173}'..='\u{1D17A}' | '\u{E0000}'..='\u{E0FFF}')
}

/// Superscript port digits are caught through the NFKC form.
fn is_device_name(part: &str) -> bool {
    let stem = part
        .split('.')
        .next()
        .unwrap_or(part)
        .trim()
        .to_ascii_lowercase();
    matches!(
        stem.as_str(),
        "con" | "prn" | "aux" | "nul" | "conin$" | "conout$" | "clock$"
    ) || matches!(
        stem.as_bytes(),
        [b'c', b'o', b'm', b'0'..=b'9'] | [b'l', b'p', b't', b'0'..=b'9']
    )
}

/// Matches generated 8.3 names such as `PROGRA~1` or `TEXTUR~1.DDS`.
fn is_short_alias(part: &str) -> bool {
    let (stem, extension) = part.split_once('.').unwrap_or((part, ""));
    stem.chars().count() <= 8
        && extension.chars().count() <= 3
        && !extension.contains('.')
        && stem.rsplit_once('~').is_some_and(|(_, digits)| {
            !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())
        })
}

#[cfg(test)]
#[path = "path_tests.rs"]
mod tests;
