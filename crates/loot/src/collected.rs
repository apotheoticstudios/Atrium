//! The rules that the collections of a profile bring.
use super::{load, made, open, own, rule, rules_file, Message, Result};
use atrium_storage::{
    collections::{PluginRule, PluginRules},
    preview::Analysis,
    Store, Target,
};
use libloot::{
    metadata::{File, Group, PluginMetadata},
    Database, MergeMode,
};
use serde::Serialize;
use std::{
    collections::{HashMap, HashSet},
    sync::PoisonError,
};

/// What a collection says about a plugin or about a group, as far as it counts.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Collected {
    /// The name of the collection.
    pub collection: String,
    pub group: Option<String>,
    pub after: Vec<String>,
}

/// The rules of the user together with those of collections.
#[derive(Default)]
pub(super) struct Joined {
    /// By the name of the plugin in small letters.
    plugins: HashMap<String, Vec<Collected>>,
    pub groups: Vec<Collected>,
    /// The user's own rules for each of these plugins, and all of their groups.
    own: HashMap<String, Option<PluginMetadata>>,
    pub own_groups: Vec<Group>,
    pub messages: Vec<Message>,
}

impl Joined {
    /// Adds the rules for these plugins. The user's own rules must be complete.
    pub fn new<'a>(
        db: &mut Database,
        plugins: impl Iterator<Item = &'a str>,
        collections: Vec<(String, PluginRules)>,
    ) -> Self {
        let mut joined = Self {
            own_groups: db.user_groups().to_vec(),
            ..Self::default()
        };
        let plugins: HashMap<_, _> = plugins.map(|name| (name.to_lowercase(), name)).collect();
        for (collection, rules) in collections {
            let before = db.user_groups().to_vec();
            if join_groups(db, &rules.groups) {
                let groups = rules.groups.into_iter().map(|group| Collected {
                    collection: collection.clone(),
                    group: Some(group.name),
                    after: group.after,
                });
                joined.groups.extend(groups);
            } else {
                db.set_user_groups(before);
                let text = format!(
                    "The groups of {} do not fit the others, so LOOT left them out.",
                    quoted(&collection)
                );
                let level = "warning";
                joined.messages.push(Message { level, text });
            }
            let groups = db.groups(MergeMode::WithUserMetadata);
            let groups = groups.iter().map(|group| group.name()).collect();
            for rule in rules.plugins {
                if let Some(name) = plugins.get(&rule.name.to_lowercase()) {
                    joined.add(db, name, &collection, rule, &groups);
                }
            }
        }
        joined
    }

    fn add(
        &mut self,
        db: &mut Database,
        name: &str,
        collection: &str,
        rule: PluginRule,
        groups: &HashSet<&str>,
    ) {
        let key = name.to_lowercase();
        let known = own(db, name);
        let Some(mut data) = known.clone().or_else(|| PluginMetadata::new(name).ok()) else {
            return;
        };
        let there = |name: &String| groups.contains(name.as_str());
        let group = rule
            .group
            .filter(|name| data.group().is_none() && there(name));
        let mut files = data.load_after_files().to_vec();
        let mut after = Vec::new();
        for other in rule.after {
            let listed = |files: &[File], name: &str| {
                files
                    .iter()
                    .any(|file| file.name().as_str().eq_ignore_ascii_case(name))
            };
            // The user can want the opposite.
            let turned = self.own(db, &other);
            let turned = turned.is_some_and(|data| listed(data.load_after_files(), name));
            if !turned && !other.eq_ignore_ascii_case(name) && !listed(&files, &other) {
                files.push(File::new(other.clone()));
                after.push(other);
            }
        }
        if group.is_none() && after.is_empty() {
            return;
        }
        if let Some(group) = &group {
            data.set_group(group.clone());
        }
        data.set_load_after_files(files);
        db.discard_plugin_user_metadata(name);
        db.set_plugin_user_metadata(data);
        self.own.entry(key.clone()).or_insert(known);
        self.plugins.entry(key).or_default().push(Collected {
            collection: collection.to_owned(),
            group,
            after,
        });
    }

    pub fn is_empty(&self) -> bool {
        self.plugins.is_empty() && self.groups.is_empty()
    }

    /// What the user has himself for a plugin.
    pub fn own(&self, db: &Database, plugin: &str) -> Option<PluginMetadata> {
        match self.own.get(&plugin.to_lowercase()) {
            Some(known) => known.clone(),
            None => own(db, plugin),
        }
    }
    pub fn rules(&self, plugin: &str) -> &[Collected] {
        let rules = self.plugins.get(&plugin.to_lowercase());
        rules.map_or(&[], |rules| rules)
    }

    /// The collection that wants one plugin before another.
    pub fn why(&self, first: &str, second: &str) -> Option<String> {
        let wants = |rule: &&Collected| {
            rule.after
                .iter()
                .any(|name| name.eq_ignore_ascii_case(first))
        };
        let rule = self.rules(second).iter().find(wants)?;
        Some(quoted(&rule.collection))
    }

    /// Goes back to what the user has himself.
    pub fn leave(&mut self, db: &mut Database) {
        for (plugin, own) in self.own.drain() {
            db.discard_plugin_user_metadata(&plugin);
            if let Some(own) = own {
                db.set_plugin_user_metadata(own);
            }
        }
        db.set_user_groups(self.own_groups.clone());
        self.plugins.clear();
        self.groups.clear();
    }
}

/// The name of a collection within Markdown. It can hold anything.
fn quoted(collection: &str) -> String {
    format!("the collection `{}`", collection.replace('`', "'"))
}

/// Adds groups to those of the user. Answers whether all of them fit together.
fn join_groups(db: &mut Database, groups: &[PluginRule]) -> bool {
    let mut all = db.user_groups().to_vec();
    for new in groups {
        let known = all.iter().position(|group| group.name() == new.name);
        let known = known.map(|at| all.swap_remove(at));
        let mut after = known.map_or_else(Vec::new, |group| group.after_groups().to_vec());
        for name in &new.after {
            if !after.contains(name) {
                after.push(name.clone());
            }
        }
        all.push(Group::new(new.name.clone()).with_after_groups(after));
    }
    db.set_user_groups(all);
    db.groups_path(Group::DEFAULT_NAME, Group::DEFAULT_NAME)
        .is_ok()
}

/// Makes the groups of a collection those of the user if they chose one for a plugin. Their rule has to
/// work without the collection as well.
pub(super) fn adopt(
    db: &mut Database,
    group: &str,
    collections: &[(String, PluginRules)],
) -> Result<()> {
    let groups = db.groups(MergeMode::WithUserMetadata);
    if groups.iter().any(|known| known.name() == group) {
        return Ok(());
    }
    let has = |rules: &PluginRules| rules.groups.iter().any(|known| known.name == group);
    let found = collections.iter().find(|(_, rules)| has(rules));
    if let Some((_, rules)) = found {
        let before = db.user_groups().to_vec();
        if !join_groups(db, &rules.groups) {
            db.set_user_groups(before);
        }
    }
    Ok(())
}

/// The rules for the plugins of a profile that the user or a collection made, for a collection
/// that the user exports. `analysis` is the result of a check of the profile.
pub fn rules(store: &Store, target: &Target, analysis: &Analysis) -> Result<PluginRules> {
    let folder = store.loot_folder()?;
    let local = tempfile::tempdir()?;
    // This only reads lists, so any folder will do for the game.
    let game = open(&folder, local.path())?;
    let db = game.database();
    let mut db = db.write().unwrap_or_else(PoisonError::into_inner);
    let userlist = rules_file(store, &target.id)?;
    load(&mut db, &folder, local.path(), &userlist)?;
    let plugins = store.plugins(target, analysis, None)?;
    let on = plugins.iter().filter(|plugin| !plugin.mod_off);
    let names = on.map(|plugin| plugin.name.as_str());
    let collected = store.collected_rules(&target.id)?;
    Joined::new(&mut db, names.clone(), collected);
    let known = names.filter_map(|name| {
        let rule = rule(&own(&db, name)?);
        Some(PluginRule {
            name: name.to_owned(),
            group: rule.group,
            after: rule.after,
        })
    });
    let known = known.filter(|rule| rule.group.is_some() || !rule.after.is_empty());
    let groups = made(db.user_groups()).into_iter().map(|group| PluginRule {
        name: group.name,
        group: None,
        after: group.after,
    });
    Ok(PluginRules {
        plugins: known.collect(),
        groups: groups.collect(),
    })
}
