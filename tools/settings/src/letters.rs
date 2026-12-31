//! The letters of a settings file. Old editors on Windows write other ones than UTF-8, and a file
//! stays with those that it has.

/// Those of Windows-1252 from 0x80 on. The others there have the numbers of Unicode. It is a guess,
/// since each country had its own, so nothing new is written with them.
const OLD: [char; 32] = [
    '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}',
    '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}', 'ž', 'Ÿ',
];

/// The text of a file. Nothing if it is none.
pub fn read(bytes: &[u8]) -> Option<String> {
    let wide = |of: fn([u8; 2]) -> u16| {
        let (pairs, rest) = bytes[2..].as_chunks::<2>();
        let units: Vec<_> = pairs.iter().map(|pair| of(*pair)).collect();
        String::from_utf16(&units).ok().filter(|_| rest.is_empty())
    };
    let text = match bytes {
        [0xff, 0xfe, ..] => wide(u16::from_le_bytes)?,
        [0xfe, 0xff, ..] => wide(u16::from_be_bytes)?,
        _ => match str::from_utf8(bytes) {
            Ok(text) => text.into(),
            Err(_) => bytes.iter().map(|byte| old(*byte)).collect(),
        },
    };
    (!text.contains('\0')).then_some(text)
}

fn old(byte: u8) -> char {
    let odd = byte
        .checked_sub(0x80)
        .and_then(|at| OLD.get(usize::from(at)));
    odd.copied().unwrap_or(byte.into())
}

/// A new text for the file that had these bytes, with letters of the same kind. Nothing if it has
/// others that are not in it yet.
pub fn write(text: &str, before: &[u8]) -> Option<Vec<u8>> {
    let wide = |of: fn(u16) -> [u8; 2]| text.encode_utf16().flat_map(of);
    match before {
        [0xff, 0xfe, ..] => Some(
            [0xff, 0xfe]
                .into_iter()
                .chain(wide(u16::to_le_bytes))
                .collect(),
        ),
        [0xfe, 0xff, ..] => Some(
            [0xfe, 0xff]
                .into_iter()
                .chain(wide(u16::to_be_bytes))
                .collect(),
        ),
        _ if str::from_utf8(before).is_ok() => Some(text.into()),
        _ => {
            let byte = |letter: char| match letter.is_ascii() {
                true => Some(letter as u8),
                false => before
                    .iter()
                    .copied()
                    .find(|byte| !byte.is_ascii() && old(*byte) == letter),
            };
            text.chars().map(byte).collect()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_keeps_its_letters() {
        let wide = |of: fn(u16) -> [u8; 2]| "\u{feff}a=ä\r\n".encode_utf16().flat_map(of).collect();
        let files: [(Vec<u8>, &str); 5] = [
            (b"a=\xc3\xa4\r\n".into(), "a=ä\r\n"),
            (b"a=\xe4 \x93b\x94\r\n".into(), "a=ä “b”\r\n"),
            (b"\xef\xbb\xbfa=1".into(), "\u{feff}a=1"),
            (wide(u16::to_le_bytes), "a=ä\r\n"),
            (wide(u16::to_be_bytes), "a=ä\r\n"),
        ];
        for (bytes, text) in files {
            assert_eq!(read(&bytes).as_deref(), Some(text));
            assert_eq!(write(text, &bytes), Some(bytes), "{text}");
        }
        // Nobody knows which number it would have there.
        assert_eq!(write("a=ß", b"a=\xe4"), None);
        assert_eq!(write("a=b", b"a=\xe4").unwrap(), b"a=b");
        for odd in [&b"a\0b"[..], b"\xff\xfea", b"\xff\xfe\x00\xd8"] {
            assert_eq!(read(odd), None);
        }
    }
}
