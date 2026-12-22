//! Keep the user's manual order independent of constraints. Removing a rule
//! restores the previous tie order. Disabled rows retain their original slots.
use crate::{Failure, Result, Row};
use rusqlite::{params, Connection, OptionalExtension, Transaction};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    pub before: String,
    pub after: String,
}

#[derive(Clone, Default, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Policy {
    pub rules: Vec<Rule>,
    pub overrides: BTreeMap<String, String>,
}

pub(super) fn read(db: &Connection, id: &str) -> rusqlite::Result<Policy> {
    let mut stmt =
        db.prepare("SELECT earlier,later FROM priority_rules WHERE profile_id=?1 ORDER BY rowid")?;
    let rules = stmt
        .query_map([id], |r| {
            Ok(Rule {
                before: r.get(0)?,
                after: r.get(1)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    let mut stmt = db.prepare(
        "SELECT path_key,variant_id FROM file_winners WHERE profile_id=?1 ORDER BY path_key",
    )?;
    let overrides = stmt
        .query_map([id], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(Policy { rules, overrides })
}

pub(super) fn replace(tx: &Transaction<'_>, id: &str, policy: &Policy) -> Result<()> {
    tx.execute("DELETE FROM priority_rules WHERE profile_id=?1", [id])?;
    tx.execute("DELETE FROM file_winners WHERE profile_id=?1", [id])?;
    let mut insert =
        tx.prepare("INSERT INTO priority_rules(profile_id,earlier,later) VALUES (?1,?2,?3)")?;
    for rule in &policy.rules {
        insert.execute(params![id, rule.before, rule.after])?;
    }
    let mut insert =
        tx.prepare("INSERT INTO file_winners(profile_id,path_key,variant_id) VALUES (?1,?2,?3)")?;
    for (key, variant) in &policy.overrides {
        insert.execute(params![id, key, variant])?;
    }
    Ok(())
}

pub(super) fn validate_overrides(db: &Connection, rows: &[Row], policy: &Policy) -> Result<()> {
    let enabled: HashSet<_> = rows
        .iter()
        .filter(|r| r.enabled)
        .map(|r| r.variant_id.as_str())
        .collect();
    // A root file and a file under Data can map to the same path. Check
    // both index entries, then apply exactly the preview's prefix rule.
    let mut lookup = db.prepare(
        "SELECT display_path FROM variant_files
         WHERE variant_id=?1 AND path_key IN (?2,'data/'||?2)",
    )?;
    for (key, id) in &policy.overrides {
        let mut found = 0;
        let mut paths = lookup.query(params![id, key])?;
        while let Some(row) = paths.next()? {
            let display: String = row.get(0)?;
            if crate::preview::data_path(&display).is_some_and(|(_, normalized)| normalized == *key)
            {
                found += 1;
            }
        }
        if !enabled.contains(id.as_str()) || found != 1 {
            return Err(Failure::new(
                "INVALID_OVERRIDE",
                "Choose an enabled mod that supplies this file, or clear the file choice.",
            ));
        }
    }
    Ok(())
}

pub(super) struct Resolution {
    pub order: Vec<Row>,
    pub cycle: Vec<String>,
}

pub(super) fn resolve(db: &Connection, rows: &[Row], rules: &[Rule]) -> Result<Resolution> {
    let mut lookup = db.prepare("SELECT mod_id FROM variants WHERE id=?1")?;
    let mut index = HashMap::new();
    for (i, row) in rows.iter().enumerate() {
        let family: String = lookup
            .query_row([&row.variant_id], |r| r.get(0))
            .optional()?
            .ok_or(Failure::new(
                "UNKNOWN_VARIANT",
                "That version is unavailable. Reload the library.",
            ))?;
        if index.insert(family, i).is_some() {
            return Err(Failure::new(
                "DUPLICATE_MOD",
                "Choose one version of each mod.",
            ));
        }
    }
    sort(rows, &index, rules)
}

fn sort(rows: &[Row], index: &HashMap<String, usize>, rules: &[Rule]) -> Result<Resolution> {
    let mut graph = vec![Vec::new(); rows.len()];
    let mut incoming = vec![0; rows.len()];
    let mut seen = HashSet::new();
    let invalid = Failure::new(
        "INVALID_RULE",
        "Choose two different mods in this profile and avoid duplicate rules.",
    );
    for rule in rules {
        let (Some(&a), Some(&b)) = (index.get(&rule.before), index.get(&rule.after)) else {
            return Err(invalid);
        };
        if a == b || !seen.insert((a, b)) {
            return Err(invalid);
        }
        if rows[a].enabled && rows[b].enabled {
            graph[a].push(b);
            incoming[b] += 1;
        }
    }
    let enabled = rows
        .iter()
        .enumerate()
        .filter_map(|(i, r)| r.enabled.then_some(i));
    let mut ready: BTreeSet<_> = enabled.clone().filter(|&i| incoming[i] == 0).collect();
    let mut order = rows.to_vec();
    for slot in enabled {
        let Some(next) = ready.pop_first() else {
            let cycle = cycle_path(&graph, &incoming)
                .into_iter()
                .map(|i| rows[i].variant_id.clone())
                .collect();
            return Ok(Resolution {
                order: Vec::new(),
                cycle,
            });
        };
        order[slot] = rows[next].clone();
        for &to in &graph[next] {
            incoming[to] -= 1;
            if incoming[to] == 0 {
                ready.insert(to);
            }
        }
    }
    Ok(Resolution {
        order,
        cycle: Vec::new(),
    })
}

// Every remaining node has an unsorted predecessor. Following those edges
// backwards must revisit a node. Exclude any tail and reverse into rule order.
fn cycle_path(graph: &[Vec<usize>], incoming: &[usize]) -> Vec<usize> {
    let mut parents = vec![None; graph.len()];
    for (i, edges) in graph.iter().enumerate() {
        if incoming[i] > 0 {
            for &end in edges {
                parents[end] = Some(i);
            }
        }
    }
    let mut path = Vec::new();
    let mut visited = HashMap::new();
    let mut node = incoming
        .iter()
        .position(|&n| n > 0)
        .expect("unsorted nodes remain");
    loop {
        if let Some(offset) = visited.insert(node, path.len()) {
            path.push(node);
            return path[offset..].iter().rev().copied().collect();
        }
        path.push(node);
        node = parents[node].expect("remaining indegree is positive");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn resolve_names(names: &[&str], edges: &[(&str, &str)]) -> Result<Resolution> {
        let rows: Vec<_> = names
            .iter()
            .map(|n| Row {
                variant_id: n.to_string(),
                enabled: *n != "off",
            })
            .collect();
        let idx = names
            .iter()
            .enumerate()
            .map(|(i, n)| (n.to_string(), i))
            .collect();
        let rules: Vec<_> = edges
            .iter()
            .map(|(a, b)| Rule {
                before: a.to_string(),
                after: b.to_string(),
            })
            .collect();
        sort(&rows, &idx, &rules)
    }

    #[test]
    fn stable_order_keeps_disabled_slots_and_ignores_paused_rules() {
        let plan = resolve_names(
            &["a", "off", "b", "c", "d"],
            &[("c", "a"), ("d", "off"), ("off", "b")],
        )
        .unwrap();
        assert!(plan.cycle.is_empty());
        assert_eq!(
            plan.order
                .iter()
                .map(|r| r.variant_id.as_str())
                .collect::<Vec<_>>(),
            ["b", "off", "c", "a", "d"]
        );
    }

    #[test]
    fn named_cycle_excludes_downstream_nodes() {
        let plan = resolve_names(
            &["tail", "a", "b", "c", "free"],
            &[("c", "tail"), ("a", "b"), ("b", "c"), ("c", "a")],
        )
        .unwrap();
        assert!(plan.order.is_empty());
        assert_eq!(plan.cycle, ["c", "a", "b", "c"]);
    }

    #[test]
    fn rejects_missing_self_and_duplicate_edges() {
        for rules in [
            vec![("a", "missing")],
            vec![("b", "b")],
            vec![("a", "b"), ("a", "b")],
        ] {
            assert!(
                matches!(resolve_names(&["a","b"],&rules),Err(err) if err.code=="INVALID_RULE")
            );
        }
    }

    #[test]
    fn long_dependency_chains_report_the_whole_cycle_without_recursion() {
        let names = (0..2000).map(|i| format!("mod-{i}")).collect::<Vec<_>>();
        let names: Vec<_> = names.iter().map(String::as_str).collect();
        let mut rules: Vec<_> = names.windows(2).map(|pair| (pair[1], pair[0])).collect();
        let result = resolve_names(&names, &rules).unwrap();
        assert!(result
            .order
            .iter()
            .map(|row| row.variant_id.as_str())
            .eq(names.iter().rev().copied()));
        rules.push((names[0], names[1999]));
        let result = resolve_names(&names, &rules).unwrap();
        assert_eq!(result.cycle.len(), 2001);
        assert_eq!(result.cycle.first(), result.cycle.last());
    }
}
