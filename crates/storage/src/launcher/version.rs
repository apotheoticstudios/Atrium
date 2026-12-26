//! Read the fixed version from a PE32+ version resource without loading the
//! executable. Binary offsets are untrusted. Read only bounded header ranges.
use std::io::{Read, Seek, SeekFrom};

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

pub(super) fn runtime(file: &mut (impl Read + Seek)) -> Option<String> {
    let dos = bytes::<64>(file, 0)?;
    if &dos[..2] != b"MZ" {
        return None;
    }
    let pe = u64::from(dword(&dos, 60)?);
    let header = bytes::<160>(file, pe)?;
    if &header[..4] != b"PE\0\0" || word(&header, 4)? != 0x8664 || word(&header, 24)? != 0x20b {
        return None;
    }
    let count = word(&header, 6)?;
    let optional = word(&header, 20)?;
    if !(1..=96).contains(&count) || optional < 136 || dword(&header, 132)? < 3 {
        return None;
    }
    let rva = dword(&header, 152)?;
    let length = dword(&header, 156)?;
    if rva == 0 || length < 16 {
        return None;
    }
    let file_size = file.seek(SeekFrom::End(0)).ok()?;
    let mut sections = Vec::new();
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
        sections.push(region);
    }
    let resolve = |addr, size| sections.iter().find_map(|s| s.translate(addr, size));
    let base = resolve(rva, length)?;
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
    let value = bytes::<92>(file, resolve(dword(&entry, 0)?, size)?)?;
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
    Some(format!(
        "{}.{}.{}.{}",
        ms >> 16,
        ms & 0xffff,
        ls >> 16,
        ls & 0xffff
    ))
}

#[cfg(test)]
pub(super) fn fixture() -> Vec<u8> {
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
