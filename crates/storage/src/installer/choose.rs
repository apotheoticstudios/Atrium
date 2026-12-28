//! Which files an installer picks, given what was chosen so far. The page and the import both
//! ask here, so they cannot disagree.
//!
//! - After every choice, all pages are worked out again from the start. A choice counts for
//!   whatever comes after it, also on its own page. Options on a page that is not shown are off.
//! - A group that nobody touched has the options on that the mod recommends or its rules need.
//!   The mods of the profile can add to that, but never replace what the mod recommends.
//! - Of two files for the same place, the one with the higher priority counts, then the later one.
use super::{
    config::{Condition, Config, Group, Item, Rule},
    suggest::{Advice, Fit},
    Choice, Files,
};
use crate::{
    path_key::check_path,
    unpack::{limit, MAX_ENTRIES, MAX_EXPANDED},
    Failure, Result,
};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// What an option is under the current circumstances, from best to worst.
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    /// Always chosen, and cannot be taken back.
    Required,
    Recommended,
    Optional,
    /// Likely to cause trouble, but allowed.
    CouldBeUsable,
    /// Cannot be chosen.
    NotUsable,
}

/// A page of the installer.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct StepState {
    pub name: String,
    /// Hidden steps stay in the list, so that positions keep their meaning.
    pub visible: bool,
    pub groups: Vec<GroupState>,
}
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct GroupState {
    pub name: String,
    pub rule: Rule,
    /// Whether as many options are chosen as the rule needs.
    pub complete: bool,
    pub options: Vec<OptionState>,
}
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct OptionState {
    pub name: String,
    pub description: String,
    /// A path for `Package::image`.
    pub image: Option<String>,
    pub kind: Kind,
    pub selected: bool,
    /// Whether the user cannot change it.
    pub locked: bool,
    /// Mods of the profile that it goes with. These are the reason to suggest it.
    pub fits: BTreeSet<String>,
    /// Files that it goes with and that are not on in the profile.
    pub lacks: BTreeSet<String>,
}
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Problem {
    pub message: String,
    /// Whether nothing can be installed until this is solved.
    pub blocking: bool,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum State {
    Active,
    Inactive,
    Missing,
}
/// What conditions can ask about, apart from flags.
#[derive(Default)]
pub(super) struct Facts {
    /// Files that are not in here are missing.
    pub files: HashMap<String, State>,
    /// None if Atrium does not know the version, which must not lock any option.
    pub game: Option<[u32; 4]>,
    pub script_extender: Option<bool>,
    /// What the profile says about each option, in the order of the installer. Can be empty.
    pub advice: Vec<Advice>,
}

#[derive(Default)]
pub(crate) struct Plan {
    pub steps: Vec<StepState>,
    pub problems: Vec<Problem>,
    /// What the mod asks for and the profile does not have. Empty if it has everything.
    pub unmet: String,
    /// What the choices should install but the archive does not have.
    pub missing: Vec<String>,
    /// For each key, the path below Data and the number of the file in the archive.
    pub files: BTreeMap<String, (String, usize)>,
    /// What is chosen in every visible group.
    pub choices: Vec<Choice>,
}
impl Plan {
    fn note(&mut self, blocking: bool, message: String) {
        self.problems.push(Problem { message, blocking });
    }
}

type Flags<'a> = HashMap<&'a str, &'a str>;
fn met(condition: &Condition, flags: &Flags, facts: &Facts) -> bool {
    match condition {
        Condition::All(parts) => parts.iter().all(|part| met(part, flags, facts)),
        Condition::Any(parts) => parts.iter().any(|part| met(part, flags, facts)),
        Condition::File(_, key, state) => {
            *state == facts.files.get(key).copied().unwrap_or(State::Missing)
        }
        // A flag that nobody set is the same as an empty one.
        Condition::Flag(name, value) => flags.get(name.as_str()).copied().unwrap_or("") == value,
        Condition::Game(least) => facts.game.is_none_or(|game| game >= *least),
        Condition::ScriptExtender => facts.script_extender != Some(false),
    }
}

/// Says what the mod as a whole still asks for. Nothing if it has everything.
fn unmet(condition: &Condition, facts: &Facts) -> String {
    if met(condition, &Flags::new(), facts) {
        return String::new();
    }
    let list = |parts: &[Condition], between| {
        let parts = parts.iter().map(|part| unmet(part, facts));
        let parts: Vec<_> = parts.filter(|part| !part.is_empty()).collect();
        parts.join(between)
    };
    match condition {
        Condition::All(parts) => list(parts, ", "),
        Condition::Any(parts) => list(parts, " or "),
        Condition::Flag(name, value) => format!("{name} set to {value}"),
        Condition::File(name, _, State::Active) => format!("{name} turned on"),
        Condition::File(name, _, State::Inactive) => format!("{name} turned off"),
        Condition::File(name, _, State::Missing) => format!("no {name}"),
        Condition::Game(least) => {
            format!("Skyrim {} or newer", least.map(|n| n.to_string()).join("."))
        }
        Condition::ScriptExtender => "SKSE".into(),
    }
}

/// Positions in `choices` count steps, groups and options as they are listed here. A group that
/// `choices` leaves out gets what the installer suggests.
pub(super) fn evaluate(
    config: &Config,
    files: &Files,
    facts: &Facts,
    choices: &[Choice],
) -> Result<Plan> {
    let mut chosen = HashMap::new();
    for choice in choices {
        let step = config.steps.get(choice.step);
        let group = step.and_then(|step| step.groups.get(choice.group));
        if !group.is_some_and(|group| choice.options.iter().all(|&o| o < group.options.len())) {
            return Err(Failure::new(
                "INVALID_CHOICES",
                "These choices do not belong to this installer. Open the archive again.",
            ));
        }
        chosen.insert((choice.step, choice.group), &choice.options);
    }
    let mut plan = Plan::default();
    let unmet = unmet(&config.needs, facts);
    if !unmet.is_empty() {
        plan.note(false, format!("This mod asks for something that this profile does not have: {unmet}. Read its description before you use it."));
    }
    plan.unmet = unmet;
    let mut flags = Flags::new();
    let mut picked: Vec<&Item> = config.required.iter().collect();
    let nothing = Advice::default();
    let mut advice = facts.advice.iter();
    for (s, step) in config.steps.iter().enumerate() {
        let visible = met(&step.visible, &flags, facts);
        let mut groups = Vec::with_capacity(step.groups.len());
        for (g, group) in step.groups.iter().enumerate() {
            let kind = |option: &super::config::Choosable| {
                let mut kinds = option.kinds.iter();
                let found = kinds.find(|(condition, _)| met(condition, &flags, facts));
                found.map_or(option.kind, |(_, kind)| *kind)
            };
            let kinds: Vec<_> = group.options.iter().map(kind).collect();
            let choice = chosen.get(&(s, g)).map(|options| options.as_slice());
            let next = |_| advice.next().unwrap_or(&nothing);
            let advice: Vec<_> = kinds.iter().map(next).collect();
            let fits: Vec<_> = advice.iter().map(|advice| advice.fit).collect();
            let on = match visible {
                true => settle(group.rule, &kinds, &fits, choice),
                false => vec![false; kinds.len()],
            };
            for (at, option) in group.options.iter().enumerate() {
                if on[at] {
                    let set = option.flags.iter();
                    flags.extend(set.map(|(name, value)| (name.as_str(), value.as_str())));
                }
                let usable = kinds[at] != Kind::NotUsable;
                picked.extend(
                    option
                        .files
                        .iter()
                        .filter(|item| on[at] || item.always || (item.if_usable && usable)),
                );
            }
            let complaint = complaint(group, &kinds, &on).filter(|_| visible);
            let complete = complaint.is_none();
            if visible {
                if let Some(message) = complaint {
                    plan.note(true, message);
                }
                let options: Vec<_> = (0..on.len()).filter(|&at| on[at]).collect();
                let names = options.iter().map(|&at| group.options[at].name.clone());
                plan.choices.push(Choice {
                    step: s,
                    group: g,
                    names: names.collect(),
                    options,
                });
            }
            let options = group.options.iter().zip(kinds.iter().zip(&on)).zip(advice);
            let decided = decided(group.rule, &kinds);
            let fixed = |kind| matches!(kind, Kind::Required | Kind::NotUsable);
            groups.push(GroupState {
                name: group.name.clone(),
                rule: group.rule,
                complete,
                options: options
                    .map(|((option, (&kind, &selected)), advice)| OptionState {
                        name: option.name.clone(),
                        description: option.description.clone(),
                        image: option.image.clone(),
                        kind,
                        selected,
                        locked: decided || fixed(kind),
                        fits: advice.fits.clone(),
                        lacks: advice.lacks.clone(),
                    })
                    .collect(),
            });
        }
        plan.steps.push(StepState {
            name: step.name.clone(),
            visible,
            groups,
        });
    }
    let conditional = config.conditional.iter();
    let conditional = conditional.filter(|(condition, _)| met(condition, &flags, facts));
    picked.extend(conditional.flat_map(|(_, items)| items));
    // A page can show its options in another order than the document has them.
    picked.sort_by_key(|item| (item.priority, item.at));
    place(&picked, files, &mut plan)?;
    if plan.files.is_empty() {
        plan.note(
            true,
            if config.steps.is_empty() {
                "This archive has no files for Skyrim."
            } else {
                "These choices install no files. Choose at least one option that does."
            }
            .into(),
        );
    }
    Ok(plan)
}

/// Whether nothing is left to choose. A required option leaves no room in a group for one.
fn decided(rule: Rule, kinds: &[Kind]) -> bool {
    rule == Rule::All || (rule.is_single() && kinds.contains(&Kind::Required))
}

/// What the installer suggests: everything recommended, and what was made for a mod of the profile.
/// Where one is needed, the first option that could be used and goes best with the profile.
fn suggested(rule: Rule, kinds: &[Kind], fits: &[Fit]) -> Vec<usize> {
    let all = |test: &dyn Fn(usize) -> bool| (0..kinds.len()).filter(|&at| test(at)).collect();
    let recommended = |at| kinds[at] == Kind::Recommended;
    let made = |at: usize| kinds[at] == Kind::Optional && fits[at] >= Fit::Made(1);
    // The first one if several are as good.
    let best = |test: &dyn Fn(usize) -> bool| {
        let all = (0..kinds.len()).rev().filter(|&at| test(at));
        all.max_by_key(|&at| (kinds[at] == Kind::Optional, fits[at]))
    };
    let mut options: Vec<usize> = match rule.is_single() {
        true => {
            let first = (0..kinds.len()).find(|&at| recommended(at));
            first.or_else(|| best(&made)).into_iter().collect()
        }
        false => all(&|at| recommended(at) || made(at)),
    };
    let needs_one = matches!(rule, Rule::ExactlyOne | Rule::AtLeastOne);
    if needs_one && options.is_empty() && !kinds.contains(&Kind::Required) {
        let usable = |at: usize| matches!(kinds[at], Kind::Optional | Kind::CouldBeUsable);
        options.extend(best(&usable));
    }
    options
}

/// Which options are on. A group for all options has even the ones on that cannot be used, as in
/// other mod managers.
pub(super) fn settle(
    rule: Rule,
    kinds: &[Kind],
    fits: &[Fit],
    choice: Option<&[usize]>,
) -> Vec<bool> {
    if rule == Rule::All {
        return vec![true; kinds.len()];
    }
    let mut on: Vec<_> = kinds.iter().map(|kind| *kind == Kind::Required).collect();
    if decided(rule, kinds) {
        return on;
    }
    let usable = |at: &&usize| kinds[**at] != Kind::NotUsable;
    // A choice made before something else ruled it out does not count any more.
    let choice = choice.filter(|all| all.is_empty() || all.iter().any(|at| usable(&at)));
    let suggested = suggested(rule, kinds, fits);
    for &at in choice.unwrap_or(&suggested).iter().filter(usable) {
        on[at] = true;
    }
    on
}

/// Says what is wrong with the number of options that are on.
fn complaint(group: &Group, kinds: &[Kind], on: &[bool]) -> Option<String> {
    let count = on.iter().filter(|on| **on).count();
    let usable = kinds.iter().any(|kind| *kind != Kind::NotUsable);
    let name = &group.name;
    match group.rule {
        Rule::ExactlyOne | Rule::AtLeastOne if count == 0 && usable => {
            Some(format!("Choose an option in “{name}”."))
        }
        Rule::ExactlyOne | Rule::AtMostOne if count > 1 && !decided(group.rule, kinds) => {
            Some(format!("Choose only one option in “{name}”."))
        }
        _ => None,
    }
}

/// Calls `put` for every file that an item copies, with its path and key and its number in the
/// archive. A file that must not go where the item wants it has no path. Returns their number.
pub(super) fn copies(
    item: &Item,
    files: &Files,
    mut put: impl FnMut(Option<(String, String)>, usize),
) -> usize {
    let mut put = |rest: Option<&str>, at: usize| {
        let dest = match rest {
            Some(rest) if item.dest.is_empty() => rest.to_owned(),
            Some(rest) => format!("{}/{rest}", item.dest),
            None => item.dest.clone(),
        };
        // Everything goes below Data anyway, and Skyrim never looks into a Data folder there.
        // Only Root stands for the folder around Data.
        let mut dest = dest.as_str();
        while let Some((top, rest)) = dest.split_once('/') {
            let inner = rest.split('/').next().unwrap_or_default();
            let is_data = |name: &str| name.eq_ignore_ascii_case("data");
            if !is_data(top) && !(top.eq_ignore_ascii_case("root") && is_data(inner)) {
                break;
            }
            dest = rest;
        }
        put(check_path(dest, false), at);
    };
    if let Some(at) = files.file(&item.source) {
        let name = files.list[at].path.rsplit('/').next();
        put(name.filter(|_| item.keeps_name || item.dest.is_empty()), at);
        return 1;
    }
    // Keys can be shorter than the names they stand for, but have the same folders.
    let depth = files.base.matches('/').count() + item.source.matches('/').count() + 1;
    let mut found = 0;
    for at in files.below(&item.source) {
        put(files.list[at].path.splitn(depth + 1, '/').nth(depth), at);
        found += 1;
    }
    found
}

/// More copies than any real installer makes. A small one can name a large folder any number of
/// times.
pub(super) const MOST_COPIES: usize = 4 * MAX_ENTRIES;

/// Finds the files of each item. What comes later replaces what is there.
fn place(picked: &[&Item], files: &Files, plan: &mut Plan) -> Result<()> {
    const MOST_NOTES: usize = 20;
    let (mut placed, mut missing, mut refused) = (0, BTreeSet::new(), false);
    for item in picked {
        let found = copies(item, files, |path, at| match path {
            Some((path, key)) => _ = plan.files.insert(key, (path, at)),
            None => refused = true,
        });
        if found == 0 && !files.has_folder(&item.source) {
            missing.insert(item.name.as_str());
        }
        placed += found;
        if placed > MOST_COPIES {
            return Err(limit());
        }
    }
    for name in missing.into_iter().take(MOST_NOTES) {
        let message = format!("The archive lacks “{name}”, which its installer asks for.");
        plan.note(false, message);
        plan.missing.push(name.to_owned());
    }
    let bytes: u64 = plan
        .files
        .values()
        .map(|(_, at)| files.list[*at].bytes)
        .sum();
    if plan.files.len() > MAX_ENTRIES || bytes > MAX_EXPANDED {
        return Err(limit());
    }
    if refused {
        plan.note(true, "The installer of this mod uses a path that leads out of Data or that Windows does not allow. Ask the author of the mod for a corrected version.".into());
    }
    let folder = plan.files.keys().find_map(|key| {
        let mut parents = key.match_indices('/').map(|(at, _)| &key[..at]);
        parents.find_map(|parent| plan.files.get(parent))
    });
    if let Some((path, _)) = folder {
        plan.note(
            true,
            format!("“{path}” would have to be a file and a folder at once. Choose other options."),
        );
    }
    Ok(())
}
