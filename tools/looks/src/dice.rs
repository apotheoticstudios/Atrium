//! What our engine rolls for somebody, so that a page can name it before. The same as `dice` and
//! `one_of` in `looks/engine/src/core.h`: change both together. The numbers in both tests are the same.

/// How many of all get one of these. Nobody gets anything from an empty one.
pub type Share = (u32, Vec<usize>);

pub fn dice(who: u32, what: &str) -> u32 {
    rolled(add(start(who), what))
}

fn start(who: u32) -> u32 {
    who.to_le_bytes().into_iter().fold(0x811C_9DC5, one)
}

fn add(all: u32, what: &str) -> u32 {
    what.bytes().fold(all, one)
}

fn one(all: u32, byte: u8) -> u32 {
    (all ^ u32::from(byte)).wrapping_mul(0x0100_0193)
}

fn rolled(mut all: u32) -> u32 {
    all ^= all >> 16;
    all = all.wrapping_mul(0x045D_9F3B);
    all ^ (all >> 16)
}

/// First which share, and then which one of it.
pub fn one_of<T: AsRef<str>>(
    shares: &[Share],
    who: u32,
    what: &str,
    name: impl Fn(usize) -> T,
) -> Option<usize> {
    let all: u32 = shares.iter().map(|(share, _)| share).sum();
    let mut at = dice(who, &format!("kind of {what}")).checked_rem(all)?;
    let mut mine = shares.iter().filter(|(share, _)| {
        let is_mine = at < *share;
        at = at.saturating_sub(*share);
        is_mine
    });
    // As `dice` for "{what} {name}", but there can be millions of these, so without that text.
    let before = add(add(start(who), what), " ");
    let roll = |at: &&usize| rolled(add(before, name(**at).as_ref()));
    mine.next()?.1.iter().max_by_key(roll).copied()
}

/// A number for somebody who shall have another look: `look` gives something else for it, if it can.
pub fn another<T: PartialEq>(who: u32, look: impl Fn(u32) -> T) -> u32 {
    let number = |n: u8| dice(who, &format!("another look {n}"));
    let now = look(who);
    let mut others = (0..=u8::MAX).map(number);
    others
        .find(|who| look(*who) != now)
        .unwrap_or_else(|| number(0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_the_dice_of_the_engine() {
        let rolls = [
            (0, ""),
            (0x1A2B3, "shape Slim"),
            (0xFFFF_FFFF, "skin Schön"),
        ];
        let rolls = rolls.map(|(who, what)| dice(who, what));
        assert_eq!(rolls, [0xA154_C6D4, 0xFDB9_E781, 0x71D7_AE8D]);
        let names = ["Slim", "Strong", "Tall", "Schön"];
        let of = |shares: &[Share]| {
            let one = |who| one_of(shares, who, "shape", |at| names[at]);
            let first = (1..=12).map(|who| one(who).map_or(-1, |at| at as i32));
            first.collect::<Vec<_>>()
        };
        let all = of(&[(1, vec![0, 1, 2, 3])]);
        assert_eq!(all, [0, 3, 3, 0, 0, 2, 1, 2, 1, 1, 1, 3]);
        let shared = of(&[(5000, vec![1]), (2000, vec![0, 2]), (3000, vec![])]);
        assert_eq!(shared, [-1, -1, -1, -1, 1, 1, 1, 1, 0, 1, 1, -1]);
        assert_eq!(of(&[]), [-1; 12]);
    }

    #[test]
    fn another_look_is_another_one_each_time() {
        // One of them is rare.
        let shares = [(1, vec![0]), (30, vec![1]), (0, vec![2])];
        let look = |who| one_of(&shares, who, "shape", |at| at.to_string());
        for who in 1..200 {
            let next = another(who, look);
            assert_ne!(look(next), look(who));
            assert_ne!(look(another(next, look)), look(next));
            assert_eq!(another(who, look), next);
        }
        assert_ne!(another(7, |_| 0), 7);
    }

    #[test]
    fn each_gets_as_much_as_its_share() {
        let shares = [(4000, vec![0]), (500, vec![1, 2]), (5500, vec![])];
        let mut counts = [0; 4];
        for who in 0..20_000 {
            counts[one_of(&shares, who, "shape", |at| at.to_string()).unwrap_or(3)] += 1;
        }
        let near = |count: i32, share: i32| (count - share).abs() < 200;
        assert!(
            near(counts[0], 8000) && near(counts[1] + counts[2], 1000),
            "{counts:?}"
        );
        assert!(near(counts[3], 11_000), "{counts:?}");
    }
}
