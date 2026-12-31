//! When a setting counts. In the game, a menu greys it out or hides it as long as another switch
//! is off.
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(untagged)]
pub enum Needs {
    /// The switch with this ID is on.
    On(String),
    /// It always does, or never.
    Is(bool),
    /// Only the game knows it. Null in JSON.
    Unknown,
    Not {
        not: Box<Needs>,
    },
    Any {
        any: Vec<Needs>,
    },
}

use Needs::{Any, Is, Not, Unknown};

/// The switches of a page, by the number of their group.
pub type Groups = BTreeMap<u64, Needs>;

impl Needs {
    /// What MCM Helper has as `groupCondition`: a number, a list of which one is enough, or an
    /// object with a word that says how to take what is in it.
    pub fn read(condition: &Value, groups: &Groups) -> Self {
        let many = |of: &Value| match of {
            Value::Array(all) => all.iter().map(|one| Self::read(one, groups)).collect(),
            one => vec![Self::read(one, groups)],
        };
        match condition {
            // One without a switch is always on.
            Value::Number(group) => match group.as_u64() {
                Some(group) => groups.get(&group).cloned().unwrap_or(Is(true)),
                None => Unknown,
            },
            Value::Array(_) => Self::any(many(condition)),
            Value::Object(all) if all.len() == 1 => {
                let (word, of) = all.iter().next().unwrap();
                match word.as_str() {
                    "OR" => Self::any(many(of)),
                    "AND" => Self::all(many(of)),
                    "NOT" => Self::any(many(of)).not(),
                    "ONLY" => {
                        let own = |group: &u64| match of {
                            Value::Array(all) => all.contains(&(*group).into()),
                            one => *one == *group,
                        };
                        let others = groups.iter().filter(|(group, _)| !own(group));
                        let others = others.map(|(_, on)| on.clone().not());
                        Self::all(many(of).into_iter().chain(others).collect())
                    }
                    _ => Unknown,
                }
            }
            _ => Unknown,
        }
    }

    pub fn all(all: Vec<Self>) -> Self {
        Self::any(all.into_iter().map(Self::not).collect()).not()
    }

    fn any(those: Vec<Self>) -> Self {
        let mut all = Vec::new();
        for one in those {
            if one != Is(false) && !all.contains(&one) {
                all.push(one);
            }
        }
        match &all[..] {
            [] => Is(false),
            all if all.contains(&Is(true)) => Is(true),
            [one] => one.clone(),
            _ => Any { any: all },
        }
    }

    pub fn not(self) -> Self {
        match self {
            Is(is) => Is(!is),
            Unknown => Unknown,
            Not { not } => *not,
            other => Not {
                not: Box::new(other),
            },
        }
    }

    /// For the setting with this ID, if there is something to say. A switch that needs itself could
    /// never be on again.
    pub fn told(self, id: &str) -> Option<Self> {
        (!matches!(self, Is(true) | Unknown) && !self.has(id)).then_some(self)
    }

    fn has(&self, id: &str) -> bool {
        match self {
            Needs::On(other) => other == id,
            Not { not } => not.has(id),
            Any { any } => any.iter().any(|one| one.has(id)),
            Is(_) | Unknown => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Needs::On;
    use super::*;
    use serde_json::json;

    #[test]
    fn conditions_are_read_as_mcm_helper_reads_them() {
        let on = |id: &str| On(id.into());
        let groups = Groups::from([(1, on("a")), (2, on("b")), (3, Unknown)]);
        for (condition, expected) in [
            (json!(1), json!("a")),
            (json!([1, 2]), json!({ "any": ["a", "b"] })),
            (json!({ "OR": [1, 3] }), json!({ "any": ["a", null] })),
            (json!({ "NOT": 1 }), json!({ "not": "a" })),
            (json!({ "NOT": { "NOT": 1 } }), json!("a")),
            (
                json!({ "NOT": [1, 2] }),
                json!({ "not": { "any": ["a", "b"] } }),
            ),
            (
                json!({ "AND": [1, { "NOT": 2 }] }),
                json!({ "not": { "any": [{ "not": "a" }, "b"] } }),
            ),
            (
                json!({ "ONLY": [1] }),
                json!({ "not": { "any": [{ "not": "a" }, "b", null] } }),
            ),
            // Nobody has the switch of 9, so it is on.
            (json!({ "AND": [1, 9] }), json!("a")),
            (json!({ "NOT": 9 }), json!(false)),
            (json!([1, 1]), json!("a")),
        ] {
            let needs = Needs::read(&condition, &groups).told("c");
            assert_eq!(json!(needs), expected, "{condition}");
        }
        for condition in [
            json!(9),
            json!(3),
            json!([1, 9]),
            json!({ "AND": [] }),
            json!({ "AND": [9, 3] }),
            json!("1"),
            json!(-1),
            json!({ "SOME": 1 }),
        ] {
            assert_eq!(
                Needs::read(&condition, &groups).told("c"),
                None,
                "{condition}"
            );
        }
    }
}
