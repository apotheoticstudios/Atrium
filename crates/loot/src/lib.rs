//! LOOT for Atrium: suggests a load order for a profile, and passes on what LOOT's masterlist
//! knows about its plugins.
//!
//! LOOT expects all files in one game folder. It gets the real one, and in front of that a
//! temporary folder with the files of the profile. It only reads both. Its order counts once
//! `Store::plugins` saves it.
//!
//! The rules of the collections that a profile uses join those of the user each time, but never
//! get into the user's file. They are gone as soon as the collection is, and the user's own win.
mod collected;
pub use collected::{rules, Collected};

use atrium_storage::{
    plugins::{is_plugin, Line, Plugin},
    preview::Analysis,
    view::View,
    Failure, Store, Target,
};
use collected::Joined;
use libloot::{
    error::SortPluginsError,
    metadata::{
        select_message_content, File, MessageContent, MessageType, PluginCleaningData,
        PluginMetadata,
    },
    Database, EdgeType, EvalMode, Game, GameType, MergeMode, MetadataWriteOptions,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    error::Error,
    fs,
    io::{ErrorKind, Write},
    path::{Path, PathBuf},
    sync::PoisonError,
    time::UNIX_EPOCH,
};
use tempfile::NamedTempFile;

type Result<T> = std::result::Result<T, Failure>;

/// The masterlist for Skyrim SE at commit 70a7ab1 of github.com/loot/skyrimse, which is in the
/// public domain (CC0). It is in use until the user gets a newer one.
const BUNDLED: &[u8] = include_bytes!("../lists/masterlist.yaml");
/// When that commit was made, in milliseconds since 1970.
const BUNDLED_AT: u64 = 1_798_274_605_000;
/// Where newer ones are. The branch belongs to the list format that this version of libloot reads.
pub const SOURCE: &str = "https://raw.githubusercontent.com/loot/skyrimse/v0.29/masterlist.yaml";
const MASTERLIST: &str = "masterlist.yaml";
/// The user's own rules, in the file format of LOOT.
const USERLIST: &str = "userlist.yaml";
/// The Creation Kit of Skyrim SE writes this version into the header of a plugin.
const HEADER_VERSION: f32 = 1.7;

/// What the user can add to LOOT's list.
#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum Change {
    /// The group of a plugin and what it loads after. An empty rule removes the old one.
    Rule {
        plugin: String,
        group: Option<String>,
        after: Vec<String>,
    },
    /// All groups of the user. One with the name of a group from the list adds to that.
    Groups { groups: Vec<Group> },
    /// Drops all rules and groups of the user, but leaves them in a file next to the new one.
    Reset {},
    /// Gives a profile rules and groups of its own, which start as a copy of the shared ones, or
    /// goes back to those. Its own then stay in a file next to them.
    Own { on: bool },
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Group {
    pub name: String,
    pub after: Vec<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    /// The complete order that LOOT suggests. None if it cannot sort, see `problem`.
    pub order: Option<Vec<Line>>,
    pub problem: Option<String>,
    /// About the setup as a whole.
    pub messages: Vec<Message>,
    /// In the current order.
    pub plugins: Vec<Advice>,
    /// All groups, and those of them that the user made or added to.
    pub groups: Vec<Group>,
    pub own_groups: Vec<Group>,
    /// Whether the rules of the user are for this profile alone.
    pub own_rules: bool,
    /// The groups that collections made or added to.
    pub collected_groups: Vec<Collected>,
    /// When the masterlist was last updated, in milliseconds since 1970.
    pub updated: u64,
}

/// `text` is Markdown from the internet. Show links in it as links, and nothing as HTML.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Message {
    /// "error", "warning" or "say".
    pub level: &'static str,
    pub text: String,
}

#[derive(Debug, Serialize)]
pub struct Advice {
    pub name: String,
    pub group: String,
    /// The most serious ones first.
    pub messages: Vec<Message>,
    /// What the user changed.
    pub rule: Option<Rule>,
    /// What collections add to that.
    pub collected: Vec<Collected>,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Rule {
    pub group: Option<String>,
    pub after: Vec<String>,
}

/// LOOT with one profile in front of it.
pub struct Loot {
    view: View,
    game: Game,
    updated: u64,
    own_rules: bool,
    joined: Joined,
}

impl Loot {
    /// Collects all that LOOT has to see, after it saved a change to the user's rules. This needs
    /// the library, `report` does not. `analysis` is the result of a check of the profile.
    pub fn open(
        store: &Store,
        target: &Target,
        analysis: &Analysis,
        change: Option<Change>,
    ) -> Result<Self> {
        let folder = store.loot_folder()?;
        let view = store.view(target, analysis)?;
        let own = store.loot_rules(&target.id)?;
        let mut own_rules = own.try_exists()?;
        let mut userlist = rules_file(store, &target.id)?;
        // These have to work without reading the file, in case it is damaged.
        if matches!(change, Some(Change::Reset {}))
            || (own_rules && matches!(change, Some(Change::Own { on: false })))
        {
            match fs::rename(&userlist, userlist.with_extension("old.yaml")) {
                Err(error) if error.kind() == ErrorKind::NotFound => (),
                result => result?,
            }
        }
        if let Some(Change::Own { on: false }) = change {
            own_rules = false;
            userlist = folder.join(USERLIST);
        }
        let game = open(&view.game, &view.local)?;
        let collected = store.collected_rules(&target.id)?;
        let (updated, joined);
        {
            let db = game.database();
            let mut db = db.write().unwrap_or_else(PoisonError::into_inner);
            updated = load(&mut db, &folder, &view.local, &userlist)?;
            match change {
                Some(Change::Rule {
                    plugin,
                    group,
                    after,
                }) => {
                    if let Some(group) = &group {
                        collected::adopt(&mut db, group, &collected)?;
                    }
                    set_rule(&mut db, &plugin, group, after)?;
                    save_rules(&db, &userlist)?;
                }
                Some(Change::Groups { groups }) => {
                    set_groups(&mut db, groups)?;
                    save_rules(&db, &userlist)?;
                }
                // Without this file, the profile would have the shared rules again.
                Some(Change::Reset {}) if own_rules => save_rules(&db, &userlist)?,
                Some(Change::Own { on: true }) if !own_rules => {
                    save_rules(&db, &own)?;
                    own_rules = true;
                }
                Some(Change::Reset {} | Change::Own { .. }) | None => (),
            }
            let plugins = view.plugins.iter().map(|(plugin, _)| plugin.name.as_str());
            joined = Joined::new(&mut db, plugins, collected);
            view.add(analysis, &mentioned(&db, &view)?)?;
        }
        Ok(Self {
            view,
            game,
            updated,
            own_rules,
            joined,
        })
    }

    pub fn report(mut self) -> Result<Report> {
        let trouble = |error: &dyn Error| {
            let hint = "Check the profile, and the folder of Skyrim in Settings. Then try again.";
            failed("LOOT", "LOOT cannot read the plugins.", error, hint)
        };
        let game = &mut self.game;
        // Damaged plugins would stop LOOT from loading the others.
        let files = self.view.plugins.iter().map(|(_, path)| path.as_path());
        let files: Vec<_> = files.filter(|path| game.is_valid_plugin(path)).collect();
        game.set_additional_data_paths(vec![self.view.data.clone()])
            .map_err(|e| trouble(&e))?;
        game.load_current_load_order_state()
            .map_err(|e| trouble(&e))?;
        game.load_plugins(&files).map_err(|e| trouble(&e))?;

        let plugins = || self.view.plugins.iter().map(|(plugin, _)| plugin);
        let readable = plugins().filter(|plugin| game.plugin(&plugin.name).is_some());
        let enabled: HashMap<_, _> = plugins().map(|p| (p.name.as_str(), p.enabled)).collect();
        let current: Vec<_> = readable.map(|plugin| plugin.name.as_str()).collect();
        let mut sorted = game.sort_plugins(&current);
        // The user cannot change the rules of a collection, so they must not be in the way.
        if let Some(error) = sorted.as_ref().err().filter(|_| !self.joined.is_empty()) {
            let text = format!("The rules of the collections in this profile do not fit the others, so LOOT left them out. {}", explain(error, &self.joined));
            let db = game.database();
            let mut db = db.write().unwrap_or_else(PoisonError::into_inner);
            self.joined.leave(&mut db);
            drop(db);
            sorted = game.sort_plugins(&current);
            if sorted.is_ok() {
                let level = "warning";
                self.joined.messages.push(Message { level, text });
            }
        }
        let (order, problem) = match sorted {
            Err(error) => (None, Some(explain(&error, &self.joined))),
            Ok(sorted) => {
                let lines = sorted.into_iter().map(|name| Line {
                    enabled: enabled.get(name.as_str()).is_some_and(|on| *on),
                    name,
                });
                (Some(lines.collect()), None)
            }
        };

        let db = game.database();
        let db = db.read().unwrap_or_else(PoisonError::into_inner);
        let mut messages = self.joined.messages.clone();
        let general = db
            .general_messages(MergeMode::WithUserMetadata, EvalMode::Evaluate)
            .map(|messages| messages.iter().filter_map(from_list).collect())
            .unwrap_or_else(|error| vec![unchecked("your setup", &error)]);
        messages.extend(general);
        let groups = db.groups(MergeMode::WithUserMetadata);
        let known: HashSet<_> = groups.iter().map(|group| group.name()).collect();
        let joined = &self.joined;
        Ok(Report {
            order,
            problem,
            messages: serious_first(messages),
            plugins: plugins()
                .map(|plugin| advice(game, &db, &known, plugin, joined))
                .collect(),
            groups: groups.iter().map(group).collect(),
            own_groups: made(&joined.own_groups),
            own_rules: self.own_rules,
            collected_groups: joined.groups.clone(),
            updated: self.updated,
        })
    }
}

/// Keeps a newer masterlist, as downloaded from `SOURCE`. Answers whether it is another one.
pub fn update(store: &Store, list: &[u8]) -> Result<bool> {
    let folder = store.loot_folder()?;
    let mut file = NamedTempFile::new_in(&folder)?;
    file.write_all(list)?;
    let game = open(&folder, &folder)?;
    let db = game.database();
    let mut db = db.write().unwrap_or_else(PoisonError::into_inner);
    let read = db.load_masterlist(file.path());
    // An empty list has one group. An error page is not a list.
    if read.is_err() || db.groups(MergeMode::WithoutUserMetadata).len() < 2 {
        return Err(Failure::new(
            "MASTERLIST",
            "The download is not a masterlist that this version of Atrium can read. The old one stays in use.",
        ));
    }
    let old = saved(&folder).map(|(path, _)| fs::read(path)).transpose()?;
    keep(file, &folder.join(MASTERLIST))?;
    Ok(old.as_deref().unwrap_or(BUNDLED) != list)
}

/// The downloaded masterlist and when that was, unless Atrium came with a newer one since.
fn saved(folder: &Path) -> Option<(PathBuf, u64)> {
    let path = folder.join(MASTERLIST);
    let at = path.metadata().ok()?.modified().ok()?;
    let at = at.duration_since(UNIX_EPOCH).ok()?.as_millis() as u64;
    (at > BUNDLED_AT).then_some((path, at))
}

/// The user's rules that count for a profile.
fn rules_file(store: &Store, profile: &str) -> Result<PathBuf> {
    let own = store.loot_rules(profile)?;
    Ok(if own.try_exists()? {
        own
    } else {
        store.loot_folder()?.join(USERLIST)
    })
}

/// Loads the masterlist and the rules of the user. Returns when the first was last updated. The
/// temporary folder `local` may get a copy of the one that Atrium comes with.
fn load(db: &mut Database, folder: &Path, local: &Path, userlist: &Path) -> Result<u64> {
    let (masterlist, updated) = match saved(folder) {
        Some(newer) => newer,
        None => {
            let path = local.join(MASTERLIST);
            fs::write(&path, BUNDLED)?;
            (path, BUNDLED_AT)
        }
    };
    db.load_masterlist(&masterlist).map_err(|error| {
        let hint = "Update the masterlist, then try again.";
        failed(
            "MASTERLIST",
            "LOOT cannot read its masterlist.",
            &error,
            hint,
        )
    })?;
    if userlist.try_exists()? {
        db.load_userlist(userlist).map_err(|error| {
            let hint = "Fix that file, or reset your rules.";
            failed("USERLIST", "LOOT cannot read your own rules.", &error, hint)
        })?;
    }
    Ok(updated)
}

fn open(game: &Path, local: &Path) -> Result<Game> {
    Game::with_local_path(GameType::SkyrimSE, game, local).map_err(|error| {
        let hint = "Choose your Skyrim folder again in Settings.";
        failed("LOOT", "LOOT cannot open the game folder.", &error, hint)
    })
}

fn failed(code: &'static str, what: &str, error: &dyn Error, hint: &str) -> Failure {
    let message = format!("{what} {hint} Details: {}", chain(error)).into();
    Failure { code, message }
}

/// An error of libloot names its cause only in the errors behind it.
fn chain(error: &dyn Error) -> String {
    let mut text = error.to_string();
    let mut cause = error.source();
    while let Some(error) = cause {
        text += &format!(": {error}");
        cause = error.source();
    }
    text
}

/// A change that nothing can come of. Everything else shows up when LOOT sorts.
fn invalid(message: &'static str) -> Failure {
    Failure::new("INVALID_RULE", message)
}

fn set_rule(
    db: &mut Database,
    plugin: &str,
    group: Option<String>,
    after: Vec<String>,
) -> Result<()> {
    let others = || after.iter().map(String::as_str);
    if !others().chain([plugin]).all(is_plugin) {
        return Err(invalid("Rules are for plugins. Choose one from the list."));
    }
    if others().any(|name| name.eq_ignore_ascii_case(plugin)) {
        return Err(invalid("A plugin cannot load after itself."));
    }
    let groups = db.groups(MergeMode::WithUserMetadata);
    if !group
        .iter()
        .all(|name| groups.iter().any(|g| g.name() == name))
    {
        return Err(invalid(
            "This group does not exist. Choose one from the list.",
        ));
    }
    // LOOT users can have more in this entry, which stays.
    let mut rule = own(db, plugin).map_or_else(|| PluginMetadata::new(plugin), Ok);
    let rule = rule.as_mut().map_err(|error| {
        failed(
            "INVALID_RULE",
            "LOOT cannot use this name.",
            error,
            "Rename the plugin.",
        )
    })?;
    let old = rule.load_after_files().to_vec();
    let after = after.into_iter().map(|name| {
        let known = old.iter().find(|file| file.name().as_str() == name);
        known.cloned().unwrap_or_else(|| File::new(name))
    });
    rule.set_load_after_files(after.collect());
    match group {
        Some(group) => rule.set_group(group),
        None => rule.unset_group(),
    }
    db.discard_plugin_user_metadata(plugin);
    if !rule.has_name_only() {
        db.set_plugin_user_metadata(rule.clone());
    }
    Ok(())
}

fn set_groups(db: &mut Database, groups: Vec<Group>) -> Result<()> {
    let mut seen = HashSet::new();
    let fine = |name: &str| {
        name.trim() == name
            && (1..=64).contains(&name.chars().count())
            && !name.contains(char::is_control)
    };
    if !groups.iter().all(|g| fine(&g.name) && seen.insert(&g.name)) {
        return Err(invalid(
            "Give each group its own name with 1 to 64 visible characters.",
        ));
    }
    let new =
        |group: Group| libloot::metadata::Group::new(group.name).with_after_groups(group.after);
    db.set_user_groups(groups.into_iter().map(new).collect());
    // Finding any way through the groups needs all of them to fit together.
    let default = libloot::metadata::Group::DEFAULT_NAME;
    db.groups_path(default, default).map(drop).map_err(|error| {
        let what = "These groups contradict each other or name one that does not exist.";
        failed("INVALID_RULE", what, &error, "Change what they load after.")
    })
}

fn save_rules(db: &Database, path: &Path) -> Result<()> {
    let file = NamedTempFile::new_in(path.parent().unwrap_or(path))?;
    let mut options = MetadataWriteOptions::new();
    options.set_truncate(true);
    db.write_user_metadata(file.path(), &options)
        .map_err(|error| {
            let hint = "Check the free disk space, then try again.";
            failed("USERLIST", "Could not save the rules.", &error, hint)
        })?;
    keep(file, path)
}

/// Replaces a file in one step, so that a power cut leaves the old one or the new one.
fn keep(file: NamedTempFile, path: &Path) -> Result<()> {
    file.as_file().sync_all()?;
    file.persist(path).map_err(|error| error.error)?;
    Ok(())
}

/// Every file that LOOT looks at to decide what applies to these plugins.
fn mentioned(db: &Database, view: &View) -> Result<HashSet<String>> {
    let raw = EvalMode::DoNotEvaluate;
    let trouble = |error: &dyn Error| {
        let hint = "Update the masterlist, then try again.";
        failed(
            "MASTERLIST",
            "LOOT cannot read its masterlist.",
            error,
            hint,
        )
    };
    let mut names = HashSet::new();
    // Conditions put their files, and versions that do no harm here, in quotes.
    let mut look = |condition: Option<&str>| {
        let quoted = condition.unwrap_or_default().split('"').skip(1).step_by(2);
        names.extend(quoted.map(String::from));
    };
    let messages = db.general_messages(MergeMode::WithUserMetadata, raw);
    for message in messages.map_err(|e| trouble(&e))? {
        look(message.condition());
    }
    let mut files = Vec::new();
    for (plugin, _) in &view.plugins {
        let data = db.plugin_metadata(&plugin.name, MergeMode::WithUserMetadata, raw);
        let Some(data) = data.map_err(|e| trouble(&e))? else {
            continue;
        };
        data.messages().iter().for_each(|m| look(m.condition()));
        data.dirty_info().iter().for_each(|d| look(d.condition()));
        for file in [
            data.load_after_files(),
            data.requirements(),
            data.incompatibilities(),
        ]
        .concat()
        {
            look(file.condition());
            look(file.constraint());
            files.push(file.name().as_str().to_owned());
        }
    }
    names.extend(files);
    Ok(names)
}

fn own(db: &Database, plugin: &str) -> Option<PluginMetadata> {
    let own = db.plugin_user_metadata(plugin, EvalMode::DoNotEvaluate);
    own.ok().flatten().filter(|data| !data.has_name_only())
}

fn group(group: &libloot::metadata::Group) -> Group {
    Group {
        name: group.name().to_owned(),
        after: group.after_groups().to_vec(),
    }
}

/// Groups that somebody made. libloot always adds an empty default group.
fn made(groups: &[libloot::metadata::Group]) -> Vec<Group> {
    let default = libloot::metadata::Group::DEFAULT_NAME;
    let groups = groups.iter().map(group);
    let made = groups.filter(|group| group.name != default || !group.after.is_empty());
    made.collect()
}

fn advice(
    game: &Game,
    db: &Database,
    groups: &HashSet<&str>,
    plugin: &Plugin,
    joined: &Joined,
) -> Advice {
    let name = plugin.name.as_str();
    let mut messages = Vec::new();
    let data = db
        .plugin_metadata(name, MergeMode::WithUserMetadata, EvalMode::Evaluate)
        .unwrap_or_else(|error| {
            messages.push(unchecked("this plugin", &error));
            None
        })
        .unwrap_or_default();
    let mut say = |level, text| messages.push(Message { level, text });

    let holds = |condition: &str| db.evaluate(condition).unwrap_or(false);
    let exists = |file: &File| holds(&format!("file(\"{}\")", file.name().as_str()));
    if plugin.enabled {
        // The list can have several files that all stand for the same mod.
        let mut seen = HashSet::new();
        for file in data.requirements() {
            let fits = exists(file) && file.constraint().is_none_or(holds);
            if !fits && seen.insert(label(file)) {
                let text = format!("This plugin needs {}, which is missing.", label(file));
                say("error", with_detail(text, file.detail()));
            }
        }
        for file in data.incompatibilities() {
            let other = file.name().as_str();
            let there = exists(file) && (!is_plugin(other) || game.is_plugin_active(other));
            if there && seen.insert(label(file)) {
                let text = format!("This plugin does not work together with {}.", label(file));
                say("error", with_detail(text, file.detail()));
            }
        }
    }
    let group = data.group().unwrap_or("default");
    if !groups.contains(group) {
        let text = format!("This plugin is in the group `{group}`, which does not exist. Choose another group for it.");
        say("error", text);
    }
    if let Some(file) = game.plugin(name) {
        if file.is_light_plugin() && file.is_valid_as_light_plugin().is_ok_and(|valid| !valid) {
            say("error", "This light plugin has records that Skyrim cannot number. Saves made with it can break for good. Disable it and look for a fixed version.".into());
        }
        if file.header_version().is_some_and(|v| v < HEADER_VERSION) {
            say("warning", "This plugin was made for the original Skyrim and never saved with the Creation Kit of Skyrim SE. Look for a version for Skyrim SE.".into());
        }
    }
    data.dirty_info()
        .iter()
        .for_each(|d| say("warning", dirty(d)));
    messages.extend(data.messages().iter().filter_map(from_list));
    Advice {
        name: name.to_owned(),
        group: group.to_owned(),
        messages: serious_first(messages),
        rule: joined.own(db, name).as_ref().map(rule),
        collected: joined.rules(name).to_vec(),
    }
}

fn rule(data: &PluginMetadata) -> Rule {
    Rule {
        group: data.group().map(String::from),
        after: (data.load_after_files().iter())
            .map(|file| file.name().as_str().to_owned())
            .collect(),
    }
}

/// A condition can name a file that LOOT cannot read, such as a damaged program.
fn unchecked(what: &str, error: &dyn Error) -> Message {
    Message {
        level: "error",
        text: format!("LOOT could not check its notes on {what}: {}", chain(error)),
    }
}

fn english(contents: &[MessageContent]) -> Option<&str> {
    select_message_content(contents, MessageContent::DEFAULT_LANGUAGE).map(MessageContent::text)
}

fn with_detail(mut text: String, detail: &[MessageContent]) -> String {
    if let Some(detail) = english(detail) {
        text.push(' ');
        text.push_str(detail);
    }
    text
}

fn from_list(message: &libloot::metadata::Message) -> Option<Message> {
    Some(Message {
        level: match message.message_type() {
            MessageType::Say => "say",
            MessageType::Warn => "warning",
            MessageType::Error => "error",
        },
        text: english(message.content())?.to_owned(),
    })
}

fn serious_first(mut messages: Vec<Message>) -> Vec<Message> {
    let levels = ["error", "warning", "say"];
    messages.sort_by_key(|message| levels.iter().position(|level| *level == message.level));
    messages
}

/// The name of a file, or the Markdown link that the list has for it.
fn label(file: &File) -> String {
    let link = file.display_name().filter(|name| !name.is_empty());
    link.map_or_else(|| format!("`{}`", file.name().as_str()), String::from)
}

fn dirty(data: &PluginCleaningData) -> String {
    let counts = [
        (data.itm_count(), "unchanged record", "s"),
        (data.deleted_reference_count(), "deleted reference", "s"),
        (data.deleted_navmesh_count(), "deleted navmesh", "es"),
    ];
    let found: Vec<_> = (counts.iter())
        .filter(|(count, ..)| *count > 0)
        .map(|(count, what, more)| match count {
            1 => format!("1 {what}"),
            _ => format!("{count} {what}{more}"),
        })
        .collect();
    let found = match found.as_slice() {
        [] => "leftovers".to_owned(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    };
    let text = format!("{} found {found} in this plugin.", data.cleaning_utility());
    with_detail(text, data.detail())
}

/// Why LOOT cannot sort.
fn explain(error: &SortPluginsError, joined: &Joined) -> String {
    match error {
        SortPluginsError::CycleFound(cycle) => {
            let next = cycle.iter().cycle().skip(1);
            let steps = cycle.iter().zip(next).map(|(this, next)| {
                let reason = match (this.out_edge_type(), joined.why(this.name(), next.name())) {
                    (Some(EdgeType::UserLoadAfter), Some(collection)) => collection,
                    (edge, _) => edge.map_or("unknown reason", reason).to_owned(),
                };
                format!("{} before {} ({reason})", this.name(), next.name())
            });
            let steps: Vec<_> = steps.collect();
            format!("LOOT cannot sort, because these rules contradict each other: {}.", steps.join(", "))
        }
        SortPluginsError::UndefinedGroup(name) => format!("LOOT cannot sort, because the group {name} does not exist. Choose another group for the plugins in it."),
        error => format!("LOOT cannot sort. Details: {}", chain(error)),
    }
}

fn reason(edge: EdgeType) -> &'static str {
    match edge {
        EdgeType::Hardcoded => "Skyrim always does that",
        EdgeType::MasterFlag => "masters load first",
        EdgeType::Master => "the other one needs it",
        EdgeType::MasterlistRequirement | EdgeType::MasterlistLoadAfter => "masterlist",
        EdgeType::UserRequirement | EdgeType::UserLoadAfter => "your rule",
        EdgeType::MasterlistGroup => "groups of the masterlist",
        EdgeType::UserGroup => "your groups",
        EdgeType::RecordOverlap | EdgeType::AssetOverlap => "both change the same things",
        _ => "current order",
    }
}
