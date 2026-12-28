//! Changes that a collection makes to the files of a mod, in the format of bsdiff 4. A patch is a
//! list of steps. Each adds some bytes to the next ones of the old file, inserts new bytes and
//! then moves on in the old file.
use bzip2::read::BzDecoder;
use std::io::Read;

/// The largest old or new file, since both are in memory as a whole.
pub(super) const MAX: u64 = 512 << 20;
/// Real patches have thousands. A tiny file can hold any number of steps that do nothing.
const MOST_STEPS: usize = if cfg!(test) { 4 << 10 } else { 4 << 20 };

/// The new contents of a file, or None if the patch is damaged.
pub(super) fn apply(old: &[u8], patch: &[u8]) -> Option<Vec<u8>> {
    let (header, rest) = patch.split_at_checked(32)?;
    if &header[..8] != b"BSDIFF40" {
        return None;
    }
    let length = |at| usize::try_from(number(&header[at..at + 8])).ok();
    let size = length(24).filter(|size| *size as u64 <= MAX)?;
    let (steps, rest) = rest.split_at_checked(length(8)?)?;
    let (differences, extra) = rest.split_at_checked(length(16)?)?;
    let [mut steps, mut differences, mut extra] = [steps, differences, extra].map(BzDecoder::new);

    let mut new = Vec::new();
    let mut at = 0i64;
    for _ in 0..MOST_STEPS {
        if new.len() == size {
            // The checksum of each part comes at its end.
            let mut parts = [&mut steps, &mut differences, &mut extra].into_iter();
            return parts.all(|part| part.read(&mut [0]).is_ok()).then_some(new);
        }
        let mut step = [0; 24];
        steps.read_exact(&mut step).ok()?;
        let [add, insert, skip] = [0, 8, 16].map(|at| number(&step[at..at + 8]));
        let start = new.len();
        take(&mut differences, add, size, &mut new)?;
        // A step can begin before the old file and end behind it. There is nothing to add there.
        let before = usize::try_from(at.min(0).unsigned_abs()).ok()?;
        let from = old.get(usize::try_from(at.max(0)).ok()?..);
        let bytes = new[start..].iter_mut().skip(before);
        for (byte, old) in bytes.zip(from.unwrap_or_default()) {
            *byte = byte.wrapping_add(*old);
        }
        take(&mut extra, insert, size, &mut new)?;
        at = at.checked_add(add)?.checked_add(skip)?;
    }
    None
}

/// The highest bit says that a number is negative.
fn number(bytes: &[u8]) -> i64 {
    let bytes = u64::from_le_bytes(bytes.try_into().expect("eight bytes"));
    let size = (bytes & (i64::MAX as u64)) as i64;
    if bytes >> 63 == 1 {
        -size
    } else {
        size
    }
}

fn take(from: &mut impl Read, count: i64, most: usize, new: &mut Vec<u8>) -> Option<()> {
    let count = usize::try_from(count).ok()?;
    let end = new.len().checked_add(count).filter(|end| *end <= most)?;
    from.take(count as u64).read_to_end(new).ok()?;
    (new.len() == end).then_some(())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use bzip2::{read::BzEncoder, Compression};

    /// A patch of these steps: the bytes that each adds, the ones it inserts, and how far it moves.
    pub(crate) fn patch(steps: &[(&[u8], &[u8], i64)], size: i64) -> Vec<u8> {
        let signed = |n: i64| (n.unsigned_abs() | u64::from(n < 0) << 63).to_le_bytes();
        let [mut control, mut differences, mut extra] = [const { Vec::new() }; 3];
        for (add, insert, skip) in steps {
            for n in [add.len() as i64, insert.len() as i64, *skip] {
                control.extend(signed(n));
            }
            differences.extend(*add);
            extra.extend(*insert);
        }
        let packed = [control, differences, extra].map(|part| {
            let mut packed = Vec::new();
            let mut encoder = BzEncoder::new(&part[..], Compression::best());
            encoder.read_to_end(&mut packed).unwrap();
            packed
        });
        let mut all = b"BSDIFF40".to_vec();
        for n in [packed[0].len() as i64, packed[1].len() as i64, size] {
            all.extend(signed(n));
        }
        all.extend(packed.concat());
        all
    }

    #[test]
    fn adds_inserts_and_moves_and_refuses_everything_damaged() {
        let old = b"The quick brown fox";
        // Takes "The ", inserts "slow, ", takes "quick" with its first letter raised by one, and
        // goes back to the start for "The".
        let steps: [(&[u8], &[u8], i64); 3] = [
            (&[0; 4], b"slow, ", 0),
            (&[1, 0, 0, 0, 0], b"", -9),
            (&[0; 3], b"", 0),
        ];
        let good = patch(&steps, 18);
        assert_eq!(apply(old, &good).unwrap(), b"The slow, ruickThe");
        // Old bytes only count where there are any.
        let ends: [(&[u8], &[u8], i64); 3] =
            [(b"", b"", -2), (&[1; 4], b"", 15), (&[1; 4], b"", 0)];
        assert_eq!(
            apply(old, &patch(&ends, 8)).unwrap(),
            b"\x01\x01Uipy\x01\x01"
        );

        for length in 0..good.len() {
            assert_eq!(apply(old, &good[..length]), None, "{length}");
        }
        for at in 0..good.len() {
            for value in [0, 0x7F, 0x80, 0xFF] {
                let mut bad = good.clone();
                bad[at] = value;
                apply(old, &bad);
            }
        }
        for size in [-1, 17, 19, i64::MAX] {
            assert_eq!(apply(old, &patch(&steps, size)), None, "{size}");
        }
        let nothing = vec![(&b""[..], &b""[..], 0); MOST_STEPS];
        assert_eq!(apply(old, &patch(&nothing, 1)), None);
    }
}
