//! Keep the user's manual order independent of constraints. Removing a rule
//! restores the previous tie order. Disabled rows retain their original slots.
use crate::{
    mod_settings, outfits,
    path_key::fold,
    preview,
    runs::{made_from, MADE},
    Failure, Result, Row,
};
use rusqlite::{params, Connection, OptionalExtension, Transaction};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

pub(crate) const CIRCLE: Failure = Failure::new(
    "RULE_CYCLE",
    "The winners you picked go round in a circle. Change them in Conflicts.",
);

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
    /// The files that the profile does not take from a mod, by the ID of the mod and the key of
    /// the path. None leaves them as they are.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hidden: Option<Hidden>,
}
pub type Hidden = BTreeMap<String, BTreeSet<String>>;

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
    let sql = "SELECT mod_id,path_key FROM hidden_files WHERE profile_id=?1";
    let mut hidden = Hidden::new();
    let mut stmt = db.prepare(sql)?;
    let mut rows = stmt.query([id])?;
    while let Some(row) = rows.next()? {
        hidden.entry(row.get(0)?).or_default().insert(row.get(1)?);
    }
    Ok(Policy {
        rules,
        overrides,
        hidden: (!hidden.is_empty()).then_some(hidden),
    })
}

/// What a policy means that a client sent. It can leave out what it does not know. The page only
/// knows where a settings file ends up, but a choice is for the file that the mod has, so that it
/// also counts with another version of the plugin that reads it.
pub(super) fn complete(db: &Connection, id: &str, policy: Option<Policy>) -> Result<Policy> {
    let saved = read(db, id)?;
    let Some(mut policy) = policy else {
        return Ok(saved);
    };
    policy.hidden = policy.hidden.or(saved.hidden);
    let mut moved = Vec::new();
    for (key, id) in &policy.overrides {
        if let Some(own) = preview::own_key(db, id, key)? {
            moved.push((key.clone(), own.to_owned(), id.clone()));
        }
    }
    for (key, own, id) in moved {
        policy.overrides.remove(&key);
        policy.overrides.insert(own, id);
    }
    Ok(policy)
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
    if let Some(hidden) = &policy.hidden {
        tx.execute("DELETE FROM hidden_files WHERE profile_id=?1", [id])?;
        let sql =
            "INSERT OR IGNORE INTO hidden_files(profile_id,mod_id,path_key) VALUES (?1,?2,?3)";
        let mut insert = tx.prepare(sql)?;
        for (family, keys) in hidden {
            for key in keys {
                insert.execute(params![id, family, fold(key)])?;
            }
        }
    }
    Ok(())
}

pub(super) fn validate_overrides(db: &Connection, rows: &[Row], policy: &Policy) -> Result<()> {
    let enabled: HashSet<_> = rows
        .iter()
        .filter(|r| r.enabled)
        .map(|r| r.variant_id.as_str())
        .collect();
    // Files in different folders of an archive can map to the same path. Check
    // all of them, then apply exactly the preview's prefix rule.
    let mut lookup = db.prepare(
        "SELECT display_path FROM variant_files
         WHERE variant_id=?1 AND path_key IN (?2,'data/'||?2,'root/data/'||?2)",
    )?;
    let mut family = db.prepare("SELECT mod_id FROM variants WHERE id=?1")?;
    for (key, id) in &policy.overrides {
        let mut found = 0;
        let family: Option<String> = family.query_row([id], |r| r.get(0)).optional()?;
        let hidden = policy.hidden.as_ref().zip(family);
        let hidden = hidden.and_then(|(hidden, family)| hidden.get(&family));
        let hidden = hidden.is_some_and(|keys| keys.contains(key));
        let mut paths = lookup.query(params![id, key])?;
        while let Some(row) = paths.next()? {
            let display: String = row.get(0)?;
            if preview::data_path(&display).is_some_and(|(_, normalized)| normalized == *key) {
                found += 1;
            }
        }
        if !enabled.contains(id.as_str()) || found != 1 || hidden {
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
    let mut lookup = db.prepare(
        "SELECT v.mod_id,a.filename FROM variants v LEFT JOIN archives a ON a.variant_id=v.id
         WHERE v.id=?1",
    )?;
    let mut index = HashMap::new();
    let mut built = Built::default();
    for (i, row) in rows.iter().enumerate() {
        let (family, file): (String, Option<String>) = lookup
            .query_row([&row.variant_id], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?
            .ok_or(Failure::new(
                "UNKNOWN_VARIANT",
                "That version is unavailable. Reload the library.",
            ))?;
        match file.filter(|_| row.enabled && row.variant_id.starts_with(MADE)) {
            Some(file) if file == made_from(mod_settings::SUBJECT) => built.part = Some(i),
            Some(file) if file == made_from(outfits::SUBJECT) => built.here = Some(i),
            Some(file) if fold(&file).contains("bodyslide") => built.by_hand.push(i),
            _ => {}
        }
        if index.insert(family, i).is_some() {
            return Err(Failure::new(
                "DUPLICATE_MOD",
                "Choose one version of each mod.",
            ));
        }
    }
    sort(rows, &index, rules, &built)
}

/// What some tools made in a profile, by the places of their mods.
#[derive(Default)]
struct Built {
    /// The part of Mod settings for the game. It brings empty lists, so any mod that has some counts
    /// more.
    part: Option<usize>,
    /// What Outfit builder built.
    here: Option<usize>,
    /// What somebody built with BodySlide.
    by_hand: Vec<usize>,
}

fn sort(
    rows: &[Row],
    index: &HashMap<String, usize>,
    rules: &[Rule],
    built: &Built,
) -> Result<Resolution> {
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
    // What a tool made from the other mods comes after them, unless a rule says otherwise. One that
    // has to lose to a mod goes first, so that this mod does not win over the others too. Of two
    // tools the later one wins, since it works with what the other one made. The part for the game
    // comes before all mods.
    let free: Vec<_> = graph.iter().map(Vec::is_empty).collect();
    let turn = |i: usize| {
        let part = built.part == Some(i);
        let made = rows[i].variant_id.starts_with(MADE) && !part;
        (!part, made, made && free[i], i)
    };
    // Outfit builder follows the profile, and BodySlide only what somebody chose there once.
    if let Some(here) = built.here.filter(|&here| free[here]) {
        for &by_hand in &built.by_hand {
            if seen.insert((by_hand, here)) {
                graph[by_hand].push(here);
                incoming[here] += 1;
            }
        }
    }
    let ready = enabled.clone().filter(|&i| incoming[i] == 0);
    let mut ready: BTreeSet<_> = ready.map(turn).collect();
    let mut order = rows.to_vec();
    for slot in enabled {
        let Some((.., next)) = ready.pop_first() else {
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
                ready.insert(turn(to));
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
        let place = |name| names.iter().position(|one| *one == name);
        let built = Built {
            part: place("made-part"),
            here: place("made-outfits"),
            by_hand: place("made-bodyslide").into_iter().collect(),
        };
        sort(&rows, &idx, &rules, &built)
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
    fn what_a_tool_made_comes_last_unless_a_rule_says_otherwise() {
        let names = ["made-1", "a", "off", "made-2", "b", "c"];
        let order = |rules: &[(&str, &str)]| {
            let order = resolve_names(&names, rules).unwrap().order;
            let ids: Vec<_> = order.into_iter().map(|row| row.variant_id).collect();
            ids.join(" ")
        };
        assert_eq!(order(&[]), "a b off c made-1 made-2");
        assert_eq!(order(&[("made-1", "a")]), "b c off made-1 a made-2");
        assert_eq!(order(&[("made-2", "b")]), "a c off made-2 b made-1");
        assert_eq!(order(&[("made-2", "made-1")]), "a b off c made-2 made-1");

        // The outfits of Atrium win over those of BodySlide, unless they have to lose to a mod.
        let names = ["made-outfits", "a", "made-bodyslide"];
        let order = |rules| {
            let order = resolve_names(&names, rules).unwrap().order;
            let ids: Vec<_> = order.into_iter().map(|row| row.variant_id).collect();
            ids.join(" ")
        };
        assert_eq!(order(&[]), "a made-bodyslide made-outfits");
        let rule = [("made-outfits", "made-bodyslide")];
        assert_eq!(order(&rule), "a made-outfits made-bodyslide");
        let rule = [("made-outfits", "a")];
        assert_eq!(order(&rule), "made-outfits a made-bodyslide");

        // PGPatcher works with the outfits, so it wins if it was the later one.
        let order = |names: &[&str]| {
            let order = resolve_names(names, &[]).unwrap().order;
            let ids: Vec<_> = order.into_iter().map(|row| row.variant_id).collect();
            ids.join(" ")
        };
        let new = "made-outfits made-patched";
        assert_eq!(order(&["made-outfits", "made-patched"]), new);
        let old = "made-patched made-outfits";
        assert_eq!(order(&["made-patched", "made-outfits"]), old);
        let all = ["made-outfits", "made-bodyslide", "made-patched"];
        assert_eq!(order(&all), "made-bodyslide made-outfits made-patched");
        let all = ["made-outfits", "made-patched", "made-bodyslide"];
        assert_eq!(order(&all), "made-patched made-bodyslide made-outfits");
    }

    #[test]
    fn the_part_for_the_game_loses_to_all_mods_with_settings() {
        let names = ["a", "made-settings", "made-part", "list"];
        let order = |rules| {
            let order = resolve_names(&names, rules).unwrap().order;
            let ids: Vec<_> = order.into_iter().map(|row| row.variant_id).collect();
            ids.join(" ")
        };
        assert_eq!(order(&[]), "made-part a list made-settings");
        let rule = [("list", "made-part")];
        assert_eq!(order(&rule), "a list made-part made-settings");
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
