//! What can be different between versions of the same clothes, and which one the user wants.
use crate::bodies;
use crate::project::{Project, Set};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Type {
    /// Cloth that moves by itself, with FSMP.
    Physics,
    Skimpy,
    Heels,
}

/// Those further up count more.
pub const TYPES: [(Type, &str); 3] = [
    (Type::Physics, "physics"),
    (Type::Skimpy, "skimpy"),
    (Type::Heels, "heels"),
];

/// One type, and whether the clothes should have it.
pub type Rule = (Type, bool);

/// `physics` or `no-physics`.
pub fn rule(text: &str) -> Option<Rule> {
    let own = text.strip_prefix("no-");
    let mut all = TYPES.iter();
    let kind = all.find(|(_, name)| *name == own.unwrap_or(text))?;
    Some((kind.0, own.is_none()))
}

impl Type {
    /// Words for clothes that have it, and for those that do not.
    fn words(self) -> (&'static [&'static str], &'static [&'static str]) {
        match self {
            Self::Physics => (&["hdt", "smp", "fsmp", "physics"], &["static"]),
            Self::Skimpy => (
                &[
                    "skimpy",
                    "slutty",
                    "revealing",
                    "sexy",
                    "lewd",
                    "topless",
                    "bottomless",
                    "nude",
                    "naked",
                    "nsfw",
                ],
                &["modest", "covered", "sfw"],
            ),
            // Two ways to stand higher on them.
            Self::Heels => (&["heel", "heels", "hh", "nioverride"], &["flat", "flats"]),
        }
    }

    /// Whether the name says that it has this. `None` if it says nothing.
    fn named(self, name: &str) -> Option<bool> {
        let (with, without) = self.words();
        let mut all = bodies::words(name);
        all.dedup();
        // "HDT Hi-Heels" is about shoes, and no cloth moves.
        if self == Self::Physics && Self::Heels.named(name) == Some(true) {
            all.retain(|word| word != "hdt");
        }
        let not = |word: &str| ["no", "non", "not", "without"].contains(&word);
        let mut told = None;
        for (at, word) in all.iter().enumerate() {
            let before = at > 0 && not(&all[at - 1]);
            let is_not = |no: &&str| {
                word.strip_prefix(*no)
                    .is_some_and(|word| with.contains(&word))
            };
            if without.contains(&&**word)
                || ["no", "non"].iter().any(is_not)
                || before && with.contains(&&**word)
            {
                return Some(false);
            } else if with.contains(&&**word) {
                told = Some(true);
            }
        }
        told
    }

    /// Which of these have it. `None` if there is no difference, or if nothing tells.
    pub fn split(self, project: &Project, sets: &[&Set]) -> Option<Vec<bool>> {
        let differ = |all: &Vec<bool>| all.contains(&true) && all.contains(&false);
        let moves = || sets.iter().map(|set| project.needs_physics(set)).collect();
        let by_mesh = (self == Self::Physics).then(moves).filter(differ);
        by_mesh.or_else(|| {
            let named: Vec<_> = sets.iter().map(|set| self.named(&set.name)).collect();
            // Beside "Robe (No Heels)", "Robe" has some.
            let least = named.contains(&Some(true));
            let by_name = named.iter().map(|told| told.unwrap_or(!least)).collect();
            Some(by_name).filter(differ)
        })
    }
}

/// Those that follow the rules. A rule that none of them can follow does not count.
pub fn by_rules<'a>(project: &Project, sets: &[&'a Set], rules: &[Rule]) -> Vec<&'a Set> {
    let mut all = sets.to_vec();
    for (kind, _) in TYPES {
        let Some((_, wanted)) = rules.iter().find(|(own, _)| *own == kind) else {
            continue;
        };
        if let Some(has) = kind.split(project, &all) {
            let mut has = has.into_iter();
            all.retain(|_| has.next() == Some(*wanted));
        }
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_says_which_type_it_is() {
        let is = |kind: Type, expected: Option<bool>, names: &[&str]| {
            for name in names {
                assert_eq!(kind.named(name), expected, "{kind:?} {name}");
            }
        };
        let with = [
            "Robe (HDT)",
            "Robe SMP",
            "RobeSMP",
            "Robe - HDT-SMP Physics",
        ];
        is(Type::Physics, Some(true), &with);
        let without = [
            "Robe No Physics",
            "Robe (NoHDT)",
            "Robe nohdt",
            "Robe non-SMP",
            "Robe without HDT SMP",
            "Robe Static",
        ];
        is(Type::Physics, Some(false), &without);
        is(Type::Physics, None, &["Robe", "Robe 3BA", "Smprobe"]);
        let heels = ["Boots (HDT Hi-Heels)", "Boots (NiOverride)"];
        is(Type::Physics, None, &heels);
        is(Type::Heels, Some(true), &heels);
        is(Type::Heels, Some(true), &["Boots High Heels", "Boots (HH)"]);
        is(Type::Heels, Some(false), &["Boots NoHeels", "Boots Flat"]);
        is(Type::Skimpy, Some(true), &["Skimpy Robe", "Robe - Topless"]);
        is(
            Type::Skimpy,
            Some(false),
            &["Robe not revealing", "Robe SFW", "Robe nonude"],
        );
        is(Type::Skimpy, None, &["Robe", "Openwork Robe"]);
    }

    #[test]
    fn a_rule_has_a_name_for_both_sides() {
        assert_eq!(rule("physics"), Some((Type::Physics, true)));
        assert_eq!(rule("no-heels"), Some((Type::Heels, false)));
        for odd in ["", "no-", "Physics", "no physics", "no-no-heels"] {
            assert_eq!(rule(odd), None, "{odd}");
        }
    }
}
