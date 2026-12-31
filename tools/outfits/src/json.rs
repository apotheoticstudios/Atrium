//! Writes the few kinds of JSON that a page needs.

pub fn text(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' | '\\' => out.extend(['\\', c]),
            c if c < ' ' => out += &format!("\\u{:04x}", c as u32),
            c => out.push(c),
        }
    }
    out + "\""
}

/// The values are JSON already.
pub fn list(values: impl IntoIterator<Item = String>) -> String {
    let values: Vec<_> = values.into_iter().collect();
    format!("[{}]", values.join(","))
}

pub fn texts(values: &[impl AsRef<str>]) -> String {
    list(values.iter().map(|v| text(v.as_ref())))
}

/// The values are JSON already.
pub fn object<const N: usize>(fields: [(&str, String); N]) -> String {
    map(fields)
}

pub fn map(fields: impl IntoIterator<Item = (impl AsRef<str>, String)>) -> String {
    let fields = fields.into_iter();
    let fields: Vec<_> = fields
        .map(|(name, value)| format!("{}:{value}", text(name.as_ref())))
        .collect();
    format!("{{{}}}", fields.join(","))
}
