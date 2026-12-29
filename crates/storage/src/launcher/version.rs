//! Reads the version and the exports of a Windows program without loading it.
//! Binary offsets are untrusted. Read only bounded header ranges.
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::Path,
};

fn word(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(
        data.get(at..at.checked_add(2)?)?.try_into().ok()?,
    ))
}
fn dword(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(
        data.get(at..at.checked_add(4)?)?.try_into().ok()?,
    ))
}
fn bytes<const N: usize>(file: &mut (impl Read + Seek), at: u64) -> Option<[u8; N]> {
    let mut buf = [0u8; N];
    file.seek(SeekFrom::Start(at)).ok()?;
    file.read_exact(&mut buf).ok()?;
    Some(buf)
}

struct Section {
    address: u32,
    size: u32,
    offset: u32,
}
impl Section {
    fn translate(&self, rva: u32, length: u32) -> Option<u64> {
        let relative = rva.checked_sub(self.address)?;
        if relative.checked_add(length)? > self.size {
            return None;
        }
        Some(u64::from(self.offset) + u64::from(relative))
    }
}

/// Where the parts of a program or DLL are.
pub(super) struct Image {
    /// False for a 32-bit file, of which nothing else is known.
    pub is_64_bit: bool,
    /// Seconds since 1970, though newer compilers write a hash here.
    pub built: u32,
    /// Address and length.
    exports: (u32, u32),
    resources: (u32, u32),
    sections: Vec<Section>,
}
impl Image {
    /// None if Windows could not load the file.
    pub(super) fn open(file: &mut (impl Read + Seek)) -> Option<Self> {
        let dos = bytes::<64>(file, 0)?;
        if &dos[..2] != b"MZ" {
            return None;
        }
        let pe = u64::from(dword(&dos, 60)?);
        let header = bytes::<160>(file, pe)?;
        if &header[..4] != b"PE\0\0" {
            return None;
        }
        let mut image = Self {
            is_64_bit: word(&header, 4)? == 0x8664,
            built: dword(&header, 8)?,
            exports: (dword(&header, 136)?, dword(&header, 140)?),
            resources: (dword(&header, 152)?, dword(&header, 156)?),
            sections: Vec::new(),
        };
        if !image.is_64_bit {
            return Some(image);
        }
        let count = word(&header, 6)?;
        let optional = word(&header, 20)?;
        if word(&header, 24)? != 0x20b
            || !(1..=96).contains(&count)
            || optional < 136
            || dword(&header, 132)? < 3
        {
            return None;
        }
        let file_size = file.seek(SeekFrom::End(0)).ok()?;
        for i in 0..count {
            let section = bytes::<40>(file, pe + 24 + u64::from(optional) + 40 * u64::from(i))?;
            let region = Section {
                address: dword(&section, 12)?,
                size: dword(&section, 16)?,
                offset: dword(&section, 20)?,
            };
            if u64::from(region.offset) + u64::from(region.size) > file_size {
                return None;
            }
            image.sections.push(region);
        }
        Some(image)
    }
    fn resolve(&self, address: u32, length: u32) -> Option<u64> {
        let mut sections = self.sections.iter();
        sections.find_map(|section| section.translate(address, length))
    }
    /// The addresses of the first exports with these names, which have to end in a zero.
    pub(super) fn exports<const N: usize>(
        &self,
        file: &mut (impl Read + Seek),
        names: [&[u8]; N],
    ) -> Option<[Option<u32>; N]> {
        let (start, length) = self.exports;
        // Linkers put the whole table into this range. Libraries with thousands of names stay
        // well below this limit.
        if !(40..=8 << 20).contains(&length) {
            return None;
        }
        let mut table = vec![0; length as usize];
        file.seek(SeekFrom::Start(self.resolve(start, length)?))
            .ok()?;
        file.read_exact(&mut table).ok()?;
        let place = |address: u32| Some(address.checked_sub(start)? as usize);
        let field = |at| place(dword(&table, at)?);
        let (functions, named, ordinals) = (field(28)?, field(32)?, field(36)?);
        let mut found = [None; N];
        for i in 0..dword(&table, 24)? as usize {
            let name = table.get(place(dword(&table, named + 4 * i)?)?..)?;
            let Some(at) = names.iter().position(|wanted| name.starts_with(wanted)) else {
                continue;
            };
            if found[at].is_none() {
                let ordinal = word(&table, ordinals + 2 * i)?;
                found[at] = dword(&table, functions + 4 * usize::from(ordinal));
            }
        }
        Some(found)
    }
    pub(super) fn read<const N: usize>(
        &self,
        file: &mut (impl Read + Seek),
        address: u32,
    ) -> Option<[u8; N]> {
        bytes(file, self.resolve(address, N as u32)?)
    }
}

/// The version of a program or DLL. None if it has none that can be read.
pub(crate) fn version_of(path: &Path) -> Option<String> {
    runtime(&mut File::open(path).ok()?)
}
pub(super) fn runtime(file: &mut (impl Read + Seek)) -> Option<String> {
    let image = Image::open(file).filter(|image| image.is_64_bit)?;
    let (rva, length) = image.resources;
    if rva == 0 || length < 16 {
        return None;
    }
    let base = image.resolve(rva, length)?;
    let resource = |offset: u32, n: u32| {
        (offset.checked_add(n)? <= length).then_some(base + u64::from(offset))
    };
    let mut offset = 0;
    // Type (RT_VERSION), name, language, then a data entry.
    for level in 0..3 {
        let dir = bytes::<16>(file, resource(offset, 16)?)?;
        let n = u32::from(word(&dir, 12)?) + u32::from(word(&dir, 14)?);
        if n > 4096 {
            return None;
        }
        let mut selected = None;
        for i in 0..n {
            let entry = bytes::<8>(file, resource(offset.checked_add(16 + i * 8)?, 8)?)?;
            let next = dword(&entry, 4)?;
            if level == 0 && dword(&entry, 0)? != 16 {
                continue;
            }
            if (next & 0x8000_0000 != 0) == (level < 2) {
                selected = Some(next & 0x7fff_ffff);
                break;
            }
        }
        offset = selected?;
    }
    let entry = bytes::<16>(file, resource(offset, 16)?)?;
    let size = dword(&entry, 4)?;
    if size < 92 {
        return None;
    }
    let mut value = vec![0; size.min(64 * 1024) as usize];
    file.seek(SeekFrom::Start(image.resolve(dword(&entry, 0)?, size)?))
        .ok()?;
    file.read_exact(&mut value).ok()?;
    if !(92..=size).contains(&u32::from(word(&value, 0)?))
        || word(&value, 2)? != 52
        || word(&value, 4)? != 0
        || dword(&value, 40)? != 0xfeef04bd
    {
        return None;
    }
    for (i, unit) in "VS_VERSION_INFO\0".encode_utf16().enumerate() {
        if word(&value, 6 + 2 * i)? != unit {
            return None;
        }
    }
    let (ms, ls) = (dword(&value, 48)?, dword(&value, 52)?);
    // Skyrim SE 1.5.97 has only a placeholder here, and its version as text further on.
    if (ms, ls) == (0x0001_0000, 0) {
        return product_version(&value);
    }
    Some(format!(
        "{}.{}.{}.{}",
        ms >> 16,
        ms & 0xffff,
        ls >> 16,
        ls & 0xffff
    ))
}

fn product_version(resource: &[u8]) -> Option<String> {
    let units: Vec<u16> = (0..resource.len() / 2)
        .filter_map(|i| word(resource, 2 * i))
        .collect();
    let key: Vec<u16> = "ProductVersion\0".encode_utf16().collect();
    let start = units.windows(key.len()).position(|found| found == key)? + key.len();
    // Zeros may pad the key, and another one ends the text.
    let text = units[start..].iter().skip_while(|unit| **unit == 0);
    let text: String = text
        .take_while(|unit| **unit != 0)
        .take(32)
        .map(|unit| char::from_u32(u32::from(*unit)).unwrap_or('?'))
        .collect();
    let is_version =
        text.split('.').count() == 4 && text.split('.').all(|n| n.parse::<u16>().is_ok());
    is_version.then_some(text)
}

#[cfg(test)]
pub(crate) fn fixture_of([major, minor, patch]: [u32; 3]) -> Vec<u8> {
    let mut file = fixture();
    file[688..692].copy_from_slice(&(major << 16 | minor).to_le_bytes());
    file[692..696].copy_from_slice(&(patch << 16).to_le_bytes());
    file
}
#[cfg(test)]
pub(crate) fn fixture() -> Vec<u8> {
    let mut v = vec![0; 1024];
    let put = |v: &mut Vec<u8>, pos: usize, value: u32| {
        v[pos..pos + 4].copy_from_slice(&value.to_le_bytes())
    };
    v[..2].copy_from_slice(b"MZ");
    put(&mut v, 60, 64);
    put(&mut v, 64, 0x4550);
    put(&mut v, 68, 0x00018664);
    put(&mut v, 84, 240);
    put(&mut v, 88, 0x20b);
    put(&mut v, 196, 16);
    put(&mut v, 216, 0x1000);
    put(&mut v, 220, 512);
    put(&mut v, 340, 0x1000);
    put(&mut v, 344, 512);
    put(&mut v, 348, 512);
    for (dir, next) in [(512, 0x80000020), (544, 0x80000040), (576, 96)] {
        put(&mut v, dir + 12, 0x10000);
        put(&mut v, dir + 16, 16);
        put(&mut v, dir + 20, next);
    }
    put(&mut v, 608, 0x1080);
    put(&mut v, 612, 92);
    put(&mut v, 640, 92 + (52 << 16));
    for (i, c) in "VS_VERSION_INFO".bytes().enumerate() {
        v[646 + 2 * i] = c
    }
    put(&mut v, 680, 0xfeef04bd);
    put(&mut v, 688, 0x00010006);
    put(&mut v, 692, 1170 << 16);
    v
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    #[test]
    fn reads_the_text_when_the_numbers_are_a_placeholder() {
        // Adds the text to the resource, whose size is in two places, and clears the numbers.
        let with = |text: &str| {
            let mut v = fixture();
            let more: Vec<u8> = format!("ProductVersion\0\0{text}\0")
                .encode_utf16()
                .flat_map(u16::to_le_bytes)
                .collect();
            v[732..732 + more.len()].copy_from_slice(&more);
            let size = 92 + more.len() as u32;
            v[612..616].copy_from_slice(&size.to_le_bytes());
            v[640..642].copy_from_slice(&(size as u16).to_le_bytes());
            v[688..692].copy_from_slice(&0x0001_0000u32.to_le_bytes());
            v[692..696].fill(0);
            runtime(&mut Cursor::new(v))
        };
        assert_eq!(with("1.5.97.0").as_deref(), Some("1.5.97.0"));
        for unknown in ["", "1.5", "1.5.97.x", "1.5.97.0.0", "99999.0.0.0"] {
            assert_eq!(with(unknown), None, "{unknown}");
        }
    }

    #[test]
    fn reads_resource_and_rejects_malformed_or_truncated_headers() {
        let v = fixture();
        assert_eq!(runtime(&mut Cursor::new(&v)).as_deref(), Some("1.6.1170.0"));
        for len in 0..732 {
            assert!(runtime(&mut Cursor::new(&v[..len])).is_none())
        }
        for offset in [
            0, 60, 64, 68, 88, 216, 220, 344, 348, 524, 528, 532, 596, 608, 612, 640, 646, 680,
        ] {
            let mut broken = v.clone();
            broken[offset..offset + 4].fill(0xff);
            assert!(runtime(&mut Cursor::new(broken)).is_none(), "{offset}");
        }
    }
}
