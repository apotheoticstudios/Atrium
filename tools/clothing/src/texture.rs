//! The colours of a texture (`.dds`), much smaller than it is: a picture of clothes is small too.
//!
//! The layout is the public description of Microsoft, of the files and of the blocks BC1 to BC7.
use std::io::{Read, Seek, SeekFrom};

/// Nothing real is larger, and a damaged file could say anything.
const LARGEST: usize = 1 << 14;
/// Red, green, blue, and how solid it is.
pub type Colour = [u8; 4];

#[derive(Debug)]
pub struct Texture {
    wide: usize,
    colours: Vec<Colour>,
}

/// How the colours stand in the file: in blocks of 4 by 4 pixels with this many bytes, or one by one
/// with the places of red, green, blue and how solid it is.
#[derive(Clone, Copy)]
enum Form {
    Blocks(usize, fn(&[u8]) -> Colour),
    Pixels(usize, [Option<usize>; 4]),
}

impl Texture {
    /// With at most this many colours on each side. `None` if it is damaged or has a
    /// form that nobody uses for clothes.
    pub fn read(file: &mut (impl Read + Seek), enough: usize) -> Option<Self> {
        let mut head = [0; 128];
        file.read_exact(&mut head).ok()?;
        let number = |at: usize| u32::from_le_bytes([0, 1, 2, 3].map(|i| head[at + i]));
        let size = |at| usize::try_from(number(at)).ok();
        if &head[..4] != b"DDS " {
            return None;
        }
        let form = if &head[84..88] == b"DX10" {
            let mut more = [0; 20];
            file.read_exact(&mut more).ok()?;
            match more[0] {
                28 | 29 => Form::Pixels(4, [Some(0), Some(1), Some(2), Some(3)]),
                87 | 91 => Form::Pixels(4, [Some(2), Some(1), Some(0), Some(3)]),
                88 | 93 => Form::Pixels(4, [Some(2), Some(1), Some(0), None]),
                70..=72 => Form::Blocks(8, bc1),
                73..=75 => Form::Blocks(16, bc2),
                76..=78 => Form::Blocks(16, bc3),
                97..=99 => Form::Blocks(16, bc7),
                _ => return None,
            }
        } else {
            match &head[84..88] {
                b"DXT1" => Form::Blocks(8, bc1),
                b"DXT2" | b"DXT3" => Form::Blocks(16, bc2),
                b"DXT4" | b"DXT5" => Form::Blocks(16, bc3),
                [0, 0, 0, 0] if [24, 32].contains(&number(88)) => {
                    let place = |at| match number(at) {
                        0xFF => Some(0),
                        0xFF00 => Some(1),
                        0xFF_0000 => Some(2),
                        0xFF00_0000 if number(88) == 32 => Some(3),
                        _ => None,
                    };
                    Form::Pixels(size(88)? / 8, [92, 96, 100, 104].map(place))
                }
                _ => return None,
            }
        };
        let (mut high, mut wide) = (size(12)?, size(16)?);
        let is_real = |side| (1..=LARGEST).contains(&side);
        if !is_real(high) || !is_real(wide) {
            return None;
        }
        // It comes again and again, each time half as large.
        let (mut before, mut smaller) = (0, number(28).max(1) - 1);
        loop {
            let (columns, rows, bytes) = match form {
                Form::Blocks(bytes, _) => (wide.div_ceil(4), high.div_ceil(4), bytes),
                Form::Pixels(bytes, _) => (wide, high, bytes),
            };
            let size = columns * rows * bytes;
            if columns.max(rows) > enough && smaller > 0 {
                before += size;
                smaller -= 1;
                (wide, high) = ((wide / 2).max(1), (high / 2).max(1));
                continue;
            }
            let start = file.seek(SeekFrom::Current(before.try_into().ok()?)).ok()?;
            if file.seek(SeekFrom::End(0)).ok()? < start + size as u64 {
                return None;
            }
            let colour = |bytes: &[u8]| match form {
                Form::Blocks(_, colour) => colour(bytes),
                Form::Pixels(_, places) => places.map(|at| at.map_or(255, |at| bytes[at])),
            };
            // A large file without smaller ones in it: some of the rows, and some of each row.
            let step = columns.max(rows).div_ceil(enough);
            let (mut row, mut colours) = (vec![0; columns * bytes], Vec::new());
            for at in (0..rows).step_by(step) {
                let at = start + (at * row.len()) as u64;
                file.seek(SeekFrom::Start(at)).ok()?;
                file.read_exact(&mut row).ok()?;
                colours.extend(row.chunks(bytes).step_by(step).map(colour));
            }
            let wide = columns.div_ceil(step);
            return Some(Self { wide, colours });
        }
    }

    /// How many are in a row, and the colours by rows, with no more than `most` on each side.
    pub fn at_most(&self, most: usize) -> (usize, Vec<Colour>) {
        let high = self.colours.len() / self.wide;
        let step = self.wide.max(high).div_ceil(most);
        let rows = self.colours.chunks(self.wide).step_by(step);
        let colours = rows.flat_map(|row| row.iter().step_by(step).copied());
        (self.wide.div_ceil(step), colours.collect())
    }

    /// The colour at this place, from 0 to 1 on both sides. Outside of that it begins again.
    pub fn at(&self, [x, y]: [f32; 2]) -> Colour {
        let high = self.colours.len() / self.wide;
        let place = |at: f32, count| ((at.rem_euclid(1.) * count as f32) as usize).min(count - 1);
        self.colours[place(y, high) * self.wide + place(x, self.wide)]
    }
}

/// The lowest bits first.
struct Bits(u128);

impl Bits {
    fn of(bytes: &[u8]) -> Self {
        let bytes = bytes.iter().rev();
        Self(bytes.fold(0, |all, byte| all << 8 | u128::from(*byte)))
    }

    fn take(&mut self, count: u32) -> u32 {
        let now = self.0 & ((1 << count) - 1);
        self.0 >>= count;
        now as u32
    }
}

fn bc1(block: &[u8]) -> Colour {
    colours(block, false)
}

fn bc2(block: &[u8]) -> Colour {
    let solid = block[..8].iter().flat_map(|two| [two & 0xF, two >> 4]);
    let solid: u32 = solid.map(|part| u32::from(part) * 17).sum();
    let [red, green, blue, _] = colours(&block[8..], true);
    [red, green, blue, (solid / 16) as u8]
}

fn bc3(block: &[u8]) -> Colour {
    let (a, b) = (u32::from(block[0]), u32::from(block[1]));
    let mut bits = Bits::of(&block[2..8]);
    let solid = |place: u32| match place {
        0 => a,
        1 => b,
        _ if a > b => ((8 - place) * a + (place - 1) * b) / 7,
        6 => 0,
        7 => 255,
        _ => ((6 - place) * a + (place - 1) * b) / 5,
    };
    let sum: u32 = (0..16).map(|_| solid(bits.take(3))).sum();
    let [red, green, blue, _] = colours(&block[8..], true);
    [red, green, blue, (sum / 16) as u8]
}

/// Two colours, and for each pixel how much it has of both. The other form of it has clear pixels.
fn colours(block: &[u8], always_solid: bool) -> Colour {
    let mut bits = Bits::of(block);
    let ends = [bits.take(16), bits.take(16)];
    let is_solid = always_solid || ends[0] > ends[1];
    // Of the first, of the second, and of both together.
    let (mut parts, mut count) = ([0; 2], 0);
    for _ in 0..16 {
        let part = match (bits.take(2), is_solid) {
            (0, _) => [6, 0],
            (1, _) => [0, 6],
            (2, true) => [4, 2],
            (_, true) => [2, 4],
            (2, false) => [3, 3],
            _ => continue,
        };
        count += 1;
        parts = [parts[0] + part[0], parts[1] + part[1]];
    }
    let channel = |shift: u32, size: u32| {
        let of = |end: u32| (end >> shift & ((1 << size) - 1)) * 255 / ((1 << size) - 1);
        let sum = of(ends[0]) * parts[0] + of(ends[1]) * parts[1];
        (sum / (6 * count.max(1))) as u8
    };
    [
        channel(11, 5),
        channel(5, 6),
        channel(0, 5),
        (count * 255 / 16) as u8,
    ]
}

/// The eight ways to pack a block: into how many parts it is cut, the bits that say how, those of a
/// colour, those of how solid it is, one more for each end, one more for both ends of a part, and
/// those of each pixel, once or twice.
const WAYS: [[u32; 8]; 8] = [
    [3, 4, 4, 0, 1, 0, 3, 0],
    [2, 6, 6, 0, 0, 1, 3, 0],
    [3, 6, 5, 0, 0, 0, 2, 0],
    [2, 6, 7, 0, 1, 0, 2, 0],
    [1, 0, 5, 6, 0, 0, 2, 3],
    [1, 0, 7, 8, 0, 0, 2, 2],
    [1, 0, 7, 7, 1, 0, 4, 0],
    [2, 6, 5, 5, 1, 0, 2, 0],
];

fn bc7(block: &[u8]) -> Colour {
    let mut bits = Bits::of(block);
    let way = bits.0.trailing_zeros();
    let Some([parts, cut, colour, solid, own, shared, first, second]) = WAYS.get(way as usize)
    else {
        return [0; 4];
    };
    bits.take(way + 1 + cut);
    let turned = bits.take(if [4, 5].contains(&way) { 2 } else { 0 }) as usize;
    let is_other = bits.take(u32::from(way == 4)) == 1;
    let count = *parts as usize * 2;
    let mut ends = vec![[0; 4]; count];
    for channel in 0..4 {
        for end in &mut ends {
            end[channel] = bits.take(if channel < 3 { *colour } else { *solid });
        }
    }
    let more: Vec<_> = (0..count as u32 * own + parts * shared)
        .map(|_| bits.take(1))
        .collect();
    for (at, end) in ends.iter_mut().enumerate() {
        let more = more.get(if *shared == 1 { at / 2 } else { at });
        for (channel, value) in end.iter_mut().enumerate() {
            let size = if channel < 3 { *colour } else { *solid };
            if size == 0 {
                *value = 255;
                continue;
            }
            let (whole, size) = more.map_or((*value, size), |bit| (*value << 1 | bit, size + 1));
            let wide = whole << (8 - size);
            *value = wide | wide >> size;
        }
    }
    let mut mixed = [0_u32; 4];
    if *parts > 1 {
        // shortcut: the middle of all ends, without looking which pixel is in which part. Only the
        // edges between two colours are packed like this. Read the parts if pictures get spots.
        for (channel, value) in mixed.iter_mut().enumerate() {
            *value = ends.iter().map(|end| end[channel]).sum::<u32>() / count as u32;
        }
    } else {
        // How much of 64 all pixels together have of the second end.
        let mut of_second = |size: u32| -> u32 {
            let all: &[u32] = match size {
                2 => &[0, 21, 43, 64],
                3 => &[0, 9, 18, 27, 37, 46, 55, 64],
                _ => &[0, 4, 9, 13, 17, 21, 26, 30, 34, 38, 43, 47, 51, 55, 60, 64],
            };
            let pixel = |at| all[bits.take(if at == 0 { size - 1 } else { size }) as usize];
            (0..16).map(pixel).sum()
        };
        let of_colour = of_second(*first);
        let of_solid = if *second > 0 {
            of_second(*second)
        } else {
            of_colour
        };
        let (of_colour, of_solid) = match is_other {
            true => (of_solid, of_colour),
            false => (of_colour, of_solid),
        };
        for (channel, value) in mixed.iter_mut().enumerate() {
            let part = if channel < 3 { of_colour } else { of_solid };
            *value = (ends[0][channel] * (1024 - part) + ends[1][channel] * part) / 1024;
        }
        if turned > 0 {
            mixed.swap(turned - 1, 3);
        }
    }
    mixed.map(|value| value as u8)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::made_nif::dds;
    use std::io::Cursor;

    fn read(file: &[u8]) -> Option<Texture> {
        Texture::read(&mut Cursor::new(file), 256)
    }

    /// Blocks with random bytes, and what the reader of macOS makes of them.
    #[test]
    fn a_block_has_its_middle_colour() {
        let check = |block: u128, expected: Colour, colour: fn(&[u8]) -> Colour, bytes: usize| {
            let found = colour(&block.to_be_bytes()[16 - bytes..]);
            let near = found.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 2);
            assert!(near, "{block:x}: {found:?} and not {expected:?}");
        };
        for (block, expected) in [
            (
                0xe5cb_a082_239e_478d_fcd3_1517_79f5_7aad,
                [93, 126, 164, 255],
            ),
            (
                0x0eb3_66d7_d9c5_4cd2_3568_f2f6_3d91_62c4,
                [186, 80, 71, 255],
            ),
            (
                0xe4fe_f7c9_a8c2_cff1_042d_099e_c4a8_8f94,
                [160, 111, 96, 255],
            ),
            (
                0x78cb_fba7_808c_8538_9453_15f6_d123_d07f,
                [140, 55, 136, 255],
            ),
            (
                0xd0ab_5729_bc02_d527_354a_dbdc_5b52_f5ed,
                [175, 53, 147, 159],
            ),
            (
                0xa069_1217_89df_9abf_90e8_8ec6_f103_97be,
                [150, 131, 216, 168],
            ),
            (
                0x403d_c35b_99ef_75c4_43cc_a15c_c8c0_c544,
                [141, 120, 239, 126],
            ),
            (
                0x80ec_8674_0edb_ce9b_2611_9e07_5fad_23d8,
                [168, 93, 101, 124],
            ),
            // There is no ninth way.
            (0, [0; 4]),
        ] {
            check(block, expected, bc7, 16);
        }
        // Red and blue, a quarter each of them and of what is in between.
        check(0x00F8_1F00_E4E4_E4E4, [127, 0, 127, 255], bc1, 8);
        // The other way round, one of the four is clear.
        check(0x1F00_00F8_E4E4_E4E4, [127, 0, 127, 191], bc1, 8);
        check(0x1F00_00F8_FFFF_FFFF, [0; 4], bc1, 8);
        check(
            0x0F0F_0F0F_0F0F_0F0F_00F8_1F00_0000_0000,
            [255, 0, 0, 127],
            bc2,
            16,
        );
        check(
            0x4080_0000_0000_0000_1F00_00F8_FFFF_FFFF,
            [170, 0, 85, 64],
            bc3,
            16,
        );
        // All of them are the seventh or the eighth of the shorter row, which are clear and solid.
        check(
            0x4080_B66D_DBB6_6DDB_1F00_00F8_0000_0000,
            [0, 0, 255, 0],
            bc3,
            16,
        );
        check(
            0x4080_FFFF_FFFF_FFFF_1F00_00F8_0000_0000,
            [0, 0, 255, 255],
            bc3,
            16,
        );
        check(
            0x8040_9224_4992_2449_1F00_00F8_0000_0000,
            [0, 0, 255, 119],
            bc3,
            16,
        );
    }

    const RED: [u8; 4] = [0, 0, 255, 255];
    const BLUE: [u8; 4] = [255, 0, 0, 255];

    #[test]
    fn a_large_one_is_read_smaller() {
        // Red in its own size, and blue where it is half as large.
        let data = [
            vec![RED; 512 * 512].concat(),
            vec![BLUE; 256 * 256].concat(),
        ]
        .concat();
        let file = dds(b"BGRA", [512, 512], 2, &data);
        assert_eq!(read(&file).unwrap().at([0.5, 0.5]), [0, 0, 255, 255]);
        // Without a smaller one, or if it is cut off.
        let alone = dds(b"BGRA", [512, 512], 1, &data);
        assert_eq!(read(&alone).unwrap().at([0.5, 0.5]), [255, 0, 0, 255]);
        assert!(read(&file[..file.len() - 1]).is_none());
        // Also if none of the rows that count is missing.
        let short = dds(b"BGRA", [512, 512], 1, &data[..512 * 512 * 4 - 1]);
        assert!(read(&short).is_none());
        assert!(read(&file[..600]).is_none() && read(&file[..100]).is_none());
        for [wide, high] in [[0, 512], [512, 0], [1 << 15, 4], [4, 1 << 31]] {
            assert!(read(&dds(b"BGRA", [wide, high], 1, &data)).is_none());
        }
        assert!(read(&dds(b"ATI2", [4, 4], 1, &data)).is_none());
        assert!(read(b"").is_none());
        assert!(read(&[b"DDX ", &alone[4..]].concat()).is_none());
    }

    #[test]
    fn finds_the_colour_of_a_place() {
        let green = [0, 255, 0, 0];
        let file = dds(b"BGRA", [2, 2], 0, &[RED, BLUE, green, RED].concat());
        let texture = read(&file).unwrap();
        for (place, expected) in [
            ([0., 0.], [255, 0, 0, 255]),
            ([0.9, 0.1], [0, 0, 255, 255]),
            ([0.1, 0.9], [0, 255, 0, 0]),
            // It begins again on all sides.
            ([1.9, 0.1], [0, 0, 255, 255]),
            ([-0.1, -1.9], [0, 0, 255, 255]),
            ([f32::NAN, f32::INFINITY], [255, 0, 0, 255]),
        ] {
            assert_eq!(texture.at(place), expected, "{place:?}");
        }
        // Blocks at the edge can have pixels that are not there.
        let blocks = [[0x00, 0xF8, 0, 0, 0, 0, 0, 0], [0x1F, 0, 0, 0, 0, 0, 0, 0]].concat();
        let texture = read(&dds(b"DXT1", [5, 1], 1, &blocks)).unwrap();
        assert_eq!(texture.at([0.4, 0.]), [255, 0, 0, 255]);
        assert_eq!(texture.at([0.6, 0.]), [0, 0, 255, 255]);
    }

    /// The newer kind of file has the kind of its blocks behind the head.
    #[test]
    fn reads_newer_files() {
        let red = [0, 0xF8, 0, 0, 0, 0, 0, 0];
        for (kind, data, expected) in [
            (71, red.to_vec(), Some([255, 0, 0, 255])),
            (77, [[255; 8], red].concat(), Some([255, 0, 0, 255])),
            (
                98,
                0x403d_c35b_99ef_75c4_43cc_a15c_c8c0_c544_u128
                    .to_be_bytes()
                    .to_vec(),
                Some([141, 120, 238, 126]),
            ),
            (28, [1, 2, 3, 4].repeat(16), Some([1, 2, 3, 4])),
            (87, [1, 2, 3, 4].repeat(16), Some([3, 2, 1, 4])),
            (88, [1, 2, 3, 4].repeat(16), Some([3, 2, 1, 255])),
            // For normals.
            (83, vec![9; 64], None),
        ] {
            let more = [kind, 3, 0, 1, 0].map(u32::to_le_bytes).concat();
            let file = dds(b"DX10", [4, 4], 1, &[more, data].concat());
            let found = read(&file).map(|texture| texture.at([0., 0.]));
            let near = |(a, b): (Colour, Colour)| a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= 1);
            assert_eq!(found.is_some(), expected.is_some(), "{kind}");
            assert!(found.zip(expected).is_none_or(near), "{kind}: {found:?}");
        }
    }
    /// A large file without smaller ones in it.
    #[test]
    fn can_be_made_smaller() {
        let pixel = |i: u8| [i, 0, 0, 255];
        let pixels: Vec<_> = (0..15).flat_map(pixel).collect();
        let texture = read(&dds(b"BGRA", [5, 3], 1, &pixels)).unwrap();
        // The first byte is blue.
        let blue = |most| {
            let (wide, colours) = texture.at_most(most);
            let blue: Vec<_> = colours.iter().map(|colour| colour[2]).collect();
            (wide, blue)
        };
        assert_eq!(blue(5), (5, (0..15).collect()));
        assert_eq!(blue(4), (3, vec![0, 2, 4, 10, 12, 14]));
        assert_eq!(blue(2), (2, vec![0, 3]));
        assert_eq!(blue(1), (1, vec![0]));
    }
}
