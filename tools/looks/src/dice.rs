//! What our engine rolls for somebody, so that a page can name it before. The same as `dice` and
//! `one_of` in `looks/engine/src/core.h`: change both together. The numbers in both tests are the same.

pub fn dice(who: u32, what: &str) -> u32 {
    let mut all: u32 = 0x811C_9DC5;
    for byte in who.to_le_bytes().iter().chain(what.as_bytes()) {
        all = (all ^ u32::from(*byte)).wrapping_mul(0x0100_0193);
    }
    all ^= all >> 16;
    all = all.wrapping_mul(0x045D_9F3B);
    all ^ (all >> 16)
}

pub fn one_of(choices: &[usize], who: u32, what: &str, name: impl Fn(usize) -> String) -> usize {
    let roll = |at: &&usize| dice(who, &format!("{what} {}", name(**at)));
    let highest = choices.iter().max_by_key(roll);
    *highest.expect("there is a choice")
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
        let of = |who| one_of(&[0, 1, 2, 3], who, "shape", |at| names[at].into());
        let first: Vec<_> = (1..=12).map(of).collect();
        assert_eq!(first, [0, 3, 3, 0, 0, 2, 1, 2, 1, 1, 1, 3]);
    }
}
