//! The rules of the user: who gets which shapes of the body, which skins and which paints.
use crate::general::{Item, Shares, Split};
use crate::special::{race_groups, races_of};
use atrium_plugins::{Data, Game, Id, Npc, Part, childish};
use serde::{Deserialize, Deserializer, Serialize, de};
use shared::bodies::{self, is_for_children};
use shared::groups::{self, GROUPS};
use shared::person::{Adults, Fits, Person, all, any, can_follow, each, several_records};
use shared::spid;
use shared::tags::{self, Tags};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::{io, slice, thread};

/// From top to bottom. The first rule that fits an NPC counts, for the shape and for the skin. For
/// paints each rule that fits counts, so an NPC can have several.
#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rules {
    pub rules: Vec<Rule>,
    /// A preset for the player's own character, who gets nothing else and nothing without this.
    pub player: Option<String>,
    /// Whoever has nothing by these rules and by the settings for other mods gets what fits.
    #[serde(default)]
    pub everybody: bool,
    /// By how many percent all that rules can be about are smaller or taller at most, each always the
    /// same. 0 is for nobody.
    #[serde(default, deserialize_with = "heights")]
    pub heights: u8,
    #[serde(default)]
    pub without: Without,
    #[serde(default)]
    pub people: People,
    /// How much of what `everybody` gives is of which kind.
    #[serde(default)]
    pub shares: Shares,
    #[serde(default)]
    pub types: Types,
    /// Old people get a shape by chance too.
    #[serde(default)]
    pub old: bool,
    /// By chance, people get what suits their work and how they live more often, see `general::WORK`.
    #[serde(default = "yes")]
    pub work: bool,
    /// Who had enough of what chance gave them, by the ID, and how often.
    #[serde(default)]
    pub again: HashMap<String, u8>,
    /// See `tags_of`.
    #[serde(skip)]
    pub tags: HashMap<Id, Tags>,
    /// See `clothes::own_bodies`.
    #[serde(skip)]
    pub own_bodies: HashSet<Id>,
    /// The largest kind of each paint and for whom it is, by its name.
    #[serde(skip)]
    pub paints: HashMap<String, (&'static str, Vec<Sex>)>,
}

/// More would make adults as small as children, and nobody would fit on a chair.
pub const MOST_HEIGHTS: u8 = 10;

/// A number, or `true` from a list that is older than the number.
fn heights<'de, D: Deserializer<'de>>(from: D) -> Result<u8, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Heights {
        Switch(bool),
        Percent(u8),
    }
    match Heights::deserialize(from) {
        Ok(Heights::Switch(on)) => Ok(if on { 4 } else { 0 }),
        Ok(Heights::Percent(percent @ 0..=MOST_HEIGHTS)) => Ok(percent),
        _ => Err(de::Error::custom(format!(
            "heights is a number from 0 to {MOST_HEIGHTS}"
        ))),
    }
}

/// Looks that nobody gets by chance, so not for `*` or `Name*` and not with `everybody`. Whoever a rule
/// gives one by its whole name still gets it.
#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Without {
    pub presets: Vec<String>,
    pub skins: Vec<String>,
    pub paints: Vec<String>,
}

/// What the user knows better about looks: by the name of each, or for all from one file of Data.
#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Types {
    pub presets: BTreeMap<String, OwnTags>,
    pub skins: BTreeMap<String, OwnTags>,
    pub paints: BTreeMap<String, OwnTags>,
    pub files: BTreeMap<String, OwnTags>,
}

/// What is not there stays as the program found it.
#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct OwnTags {
    pub kind: Option<String>,
    /// The name of a race, a group or a person, or nothing for everyone.
    #[serde(rename = "for")]
    pub made_for: Option<String>,
    /// Of a paint. A shape and a skin are made for one body.
    pub sex: Option<Whom>,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Whom {
    Female,
    Male,
    Both,
}

impl Whom {
    pub fn sexes(self) -> Vec<Sex> {
        match self {
            Self::Female => vec![Sex::Female],
            Self::Male => vec![Sex::Male],
            Self::Both => vec![Sex::Female, Sex::Male],
        }
    }
}

/// What the user has decided about people, the same for both tools for NPCs.
#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct People {
    /// They get nothing, whatever the rules say. Like `0x1A696~Skyrim.esm`.
    pub never: Vec<String>,
    /// If the rules are also about those who can follow the player.
    pub followers: bool,
    /// What the user knows better about somebody.
    pub tags: tags::Corrections,
}

/// Why no rule is about somebody.
#[derive(Clone, Copy, PartialEq)]
pub enum Kept {
    /// The user wants that.
    Never,
    Ube,
    Follower,
    /// They have a body of their own, and no rule names them.
    Body,
    /// A ghost, a Dremora or the like, and no rule names them.
    Being,
    /// The first rule for them, by its place, leaves them as they are.
    Rule(usize),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    pub name: String,
    #[serde(default)]
    pub who: Who,
    /// Whoever fits one of these lists is left out.
    pub except: Option<Who>,
    /// Presets of BodySlide. Each NPC gets one of them. In these three lists `Name*` means all
    /// whose names start like this, `*` means all, and `*/athletic` all of this kind. Here `*women` and
    /// `*men` are all for them, and `*women/athletic` too.
    #[serde(default)]
    pub presets: Vec<String>,
    /// The presets for women and for men, once `fill_in_shapes` has looked them up.
    #[serde(skip)]
    pub shapes: [Vec<String>; 2],
    /// Folders in `textures\OSkin`. Each NPC gets one of them.
    #[serde(default)]
    pub skins: Vec<String>,
    /// Paints and tattoos for RaceMenu or SlaveTats. Each NPC gets one of them.
    #[serde(default)]
    pub paints: Vec<String>,
    /// How many of 100 NPCs get a paint from this rule.
    #[serde(default = "all_of_them")]
    pub chance: u8,
    /// The color of the paint, like `#7A1F1F`. Without it the paint is as its texture.
    pub color: Option<String>,
    /// Whoever comes to this rule gets nothing by it, and by none after it.
    #[serde(default)]
    pub stay: bool,
    #[serde(skip)]
    pub source: Source,
    /// Of shapes, skins and paints.
    #[serde(skip)]
    pub splits: [Split; 3],
}

/// Those of the user count before the settings for other mods, and all others after them.
#[derive(Clone, Copy, Default, PartialEq)]
pub enum Source {
    #[default]
    User,
    /// A mod made these looks for somebody.
    MadeFor,
    General,
}

/// All presets for women, and all for men.
pub const OF_SEX: [&str; 2] = ["*women", "*men"];

impl Rule {
    /// One that gives nothing yet, and is not from the user.
    pub fn new(name: &str, who: Who, source: Source) -> Self {
        Self {
            name: name.into(),
            who,
            except: None,
            presets: Vec::new(),
            shapes: Default::default(),
            skins: Vec::new(),
            paints: Vec::new(),
            chance: all_of_them(),
            color: None,
            stay: false,
            source,
            splits: Default::default(),
        }
    }

    /// The user named single people.
    pub fn is_for_single(&self) -> bool {
        self.source == Source::User && !self.who.npcs.is_empty()
    }

    /// If this is for ghosts and so on, or for just these people, as in the clothing tool.
    fn names_beings(&self) -> bool {
        let who = &self.who;
        let is_being = |tag: &String| tags::kind_of(tag) == Some("being");
        match self.source {
            Source::User => {
                !who.npcs.is_empty() || !who.races.is_empty() || who.tags.iter().any(is_being)
            }
            Source::MadeFor => !who.npcs.is_empty(),
            Source::General => false,
        }
    }

    /// `known` are the presets for women and for men that somebody can get by chance. What fits
    /// none of them stays, so that it is named as missing.
    pub fn fill_in_shapes(&mut self, known: &[Vec<&Item>; 2]) {
        for name in std::mem::take(&mut self.presets) {
            let (of, kind) = name.split_once('/').unwrap_or((&name, ""));
            let only = OF_SEX.iter().position(|sex| sex.eq_ignore_ascii_case(of));
            let found = [0, 1].map(|sex| match only {
                Some(of) if of != sex => Vec::new(),
                Some(_) if kind.is_empty() => meant("*", &known[sex]),
                Some(_) => meant(&format!("*/{kind}"), &known[sex]),
                None => meant(&name, &known[sex]),
            });
            if found.iter().all(Vec::is_empty) {
                for all in self.shapes.iter_mut().chain([&mut self.presets]) {
                    add(all, vec![name.clone()]);
                }
                continue;
            }
            for (all, found) in self.shapes.iter_mut().zip(found) {
                add(&mut self.presets, found.clone());
                add(all, found);
            }
        }
        if let Some(sex) = self.who.sex {
            self.shapes[1 - sex as usize].clear();
        }
    }
}

impl Rules {
    /// Who gives this preset for women or for men. There can be one for each with the same name.
    pub fn naming<'a>(&'a self, preset: &'a str, sex: Sex) -> impl Iterator<Item = &'a str> {
        let gives = move |rule: &&Rule| rule.shapes[sex as usize].iter().any(|n| n == preset);
        let player = self.player.iter().filter(move |name| *name == preset);
        let rules = self.rules.iter().filter(gives).map(|rule| &*rule.name);
        rules.chain(player.map(|_| "Your character"))
    }

    /// All presets and skins that are named, and by whom.
    pub fn looks(&self) -> impl Iterator<Item = (&str, [&[String]; 3])> {
        let rules = self.rules.iter();
        let rules = rules.map(|rule| (&*rule.name, [&*rule.presets, &rule.skins, &rule.paints]));
        let player = self.player.iter();
        rules.chain(player.map(|preset| ("Your character", [slice::from_ref(preset), &[], &[]])))
    }

    /// `None` if rules can be about this one.
    pub fn kept(&self, game: &Game, npc: &Npc) -> Option<Kept> {
        if lists(&self.people.never, &game.text_id(npc.id)) {
            return Some(Kept::Never);
        }
        if is_ube(game, npc) {
            return Some(Kept::Ube);
        }
        let rules = self.about(game, npc);
        if rules.is_empty() && self.leaves_out(game, npc) {
            return Some(Kept::Follower);
        }
        if rules.is_empty() && self.is_being(npc) {
            return Some(Kept::Being);
        }
        let mut rules = rules.into_iter().peekable();
        if let Some((at, _)) = rules.next_if(|(_, first)| first.stay) {
            return Some(Kept::Rule(at));
        }
        let has_own = self.own_bodies.contains(&npc.id);
        let mut is_named = || rules.any(|(_, rule)| rule.is_for_single());
        (has_own && !is_named()).then_some(Kept::Body)
    }

    /// If nothing else counts for what the rules of this one leave open, also no settings for other
    /// mods, since the user wants that.
    pub fn ends(&self, game: &Game, npc: &Npc) -> bool {
        lists(&self.people.never, &game.text_id(npc.id))
            || self.about(game, npc).iter().any(|(_, rule)| rule.stay)
    }

    /// The rules for this one, with their places.
    pub fn fitting(&self, game: &Game, npc: &Npc) -> Vec<(usize, &Rule)> {
        if self.kept(game, npc).is_some() {
            return Vec::new();
        }
        let rules = self.about(game, npc).into_iter();
        rules.take_while(|(_, rule)| !rule.stay).collect()
    }

    /// They can follow the player, and the user wants nothing for all of these.
    pub fn leaves_out(&self, game: &Game, npc: &Npc) -> bool {
        // Whoever only may be able to counts too.
        let follows = || can_follow(&game.sources(npc, Part::Factions)) != Some(false);
        !self.people.followers && follows()
    }

    /// They are not like other people, so nothing is for them by chance.
    fn is_being(&self, npc: &Npc) -> bool {
        let tags = self.tags.get(&npc.id);
        tags.is_some_and(|tags| tags.being.is_some())
    }

    /// What the user chose for one of these alone still counts.
    fn about(&self, game: &Game, npc: &Npc) -> Vec<(usize, &Rule)> {
        let is_left_out = self.leaves_out(game, npc);
        let is_being = self.is_being(npc);
        let rules = self.rules.iter().enumerate();
        let rules = rules.filter(|(_, rule)| !is_left_out || rule.is_for_single());
        let rules = rules.filter(|(_, rule)| !is_being || rule.stay || rule.names_beings());
        rules.filter(|(_, rule)| rule.is_for(game, npc)).collect()
    }
}

fn yes() -> bool {
    true
}

fn all_of_them() -> u8 {
    100
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Sex {
    Female,
    Male,
}

impl From<bodies::Sex> for Sex {
    fn from(sex: bodies::Sex) -> Self {
        match sex {
            bodies::Sex::Female => Self::Female,
            bodies::Sex::Male => Self::Male,
        }
    }
}

/// An NPC must fit each list that has something in it. Without any, all adults are meant.
#[derive(Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Who {
    pub sex: Option<Sex>,
    /// These four by their EditorID.
    pub races: Vec<String>,
    pub classes: Vec<String>,
    pub factions: Vec<String>,
    pub keywords: Vec<String>,
    /// People with a name that everybody knows, such as "Guards", as in the clothing tool, and "Orcs".
    pub groups: Vec<String>,
    /// What people are, such as `cook`, as in the clothing tool. One of each kind, such as work and
    /// origin, must fit. See `tags.rs` there.
    pub tags: Vec<String>,
    /// The NPCs that these plugins bring.
    pub plugins: Vec<String>,
    /// Single NPCs, by their EditorID or like `0x1A696~Skyrim.esm`.
    pub npcs: Vec<String>,
    /// Those who get one of the keywords from SPID, for sure or maybe.
    #[serde(skip)]
    pub given: HashMap<Id, Fits>,
    /// The factions of the groups that are in this game.
    #[serde(skip)]
    pub of_groups: Vec<String>,
    /// The races of the groups that go by race.
    #[serde(skip)]
    pub of_races: Vec<String>,
    /// Only in rules for OSkin NG.
    #[serde(skip)]
    pub voices: Vec<String>,
    /// Only these: those with one of the tags, or whom `general` means.
    #[serde(skip)]
    pub only: Option<HashSet<Id>>,
}

/// What everybody is whom rules can be about.
pub fn tags_of(game: &Game, people: &People) -> HashMap<Id, Tags> {
    let adults: Adults = game.adults().map(|npc| (npc.id, npc)).collect();
    let all = self::people(game);
    let records = several_records(game, all.iter().copied());
    let said = tags::said(game, &people.tags, &records);
    let tags = in_parallel(&all, |npc| {
        let person = Person::new(game, &adults, npc, None);
        (npc.id, tags::of(game, &person, said.get(&npc.id)))
    });
    let mut tags: HashMap<_, _> = tags.into_iter().collect();
    // One person has one look, also if only one of the records says what they do.
    for (id, all) in &records {
        let says = all.iter().find(|id| !tags[id].work.is_empty());
        if let Some(says) = says.filter(|says| *says != id) {
            tags.insert(*id, tags[says].clone());
        }
    }
    tags
}

/// What the game must be known for. Without it a group or a tag fits nobody.
///
/// SPID gives keywords by the rules of all mods, and those count too. What depends on chance or on
/// a place is only a maybe.
pub fn look_up<'a>(
    all: impl Iterator<Item = &'a mut Who>,
    game: &Game,
    data: &Data,
    tags: &HashMap<Id, Tags>,
) -> io::Result<()> {
    let mut all: Vec<_> = all.collect();
    for who in &mut all {
        if !who.tags.is_empty() {
            let is_one = |(_, tags): &(&Id, &Tags)| tags.fit(&who.tags);
            let only = tags.iter().filter(is_one).map(|(id, _)| *id).collect();
            who.only = Some(only);
        }
        let found = who.groups.iter().filter_map(|g| groups::factions(game, g));
        let names = found.flatten().filter_map(|id| game.other(id));
        who.of_groups = names.map(|faction| faction.editor_id.clone()).collect();
        let races = who.groups.iter().filter_map(|group| races_of(group));
        who.of_races = races.flatten().collect();
    }
    all.retain(|who| !who.keywords.is_empty());
    let lines = spid::read(game, data, true)?;
    let adults: Adults = game.adults().map(|npc| (npc.id, npc)).collect();
    // For each of ours the NPCs that get one of its keywords.
    let given = |npcs: &[&Npc]| {
        let mut given = vec![Vec::new(); all.len()];
        for npc in npcs {
            let mut person = Person::new(game, &adults, npc, None);
            spid::give_keywords(&lines, game, &mut person);
            let has = |name: &String| {
                let given = person.given.get(&name.to_lowercase());
                given.copied().unwrap_or(Some(false))
            };
            for (who, given) in all.iter().zip(&mut given) {
                let fits = any(who.keywords.iter().map(has));
                if fits != Some(false) {
                    given.push((npc.id, fits));
                }
            }
        }
        given
    };
    // Thousands of lines for each of thousands of NPCs take seconds on one core.
    let npcs: Vec<_> = game.adults().collect();
    for part in in_parallel(&npcs, |npc| given(slice::from_ref(npc))) {
        for (who, given) in all.iter_mut().zip(part) {
            who.given.extend(given);
        }
    }
    Ok(())
}

/// Does the same for all of them, in the same order.
pub fn in_parallel<T: Sync, R: Send>(all: &[T], work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let cores = thread::available_parallelism().map_or(1, usize::from);
    let work = &work;
    thread::scope(|scope| {
        let parts = all.chunks(all.len().div_ceil(cores).max(1));
        let parts =
            parts.map(|part| scope.spawn(move || part.iter().map(work).collect::<Vec<_>>()));
        let parts: Vec<_> = parts.collect();
        let done = parts.into_iter().map(|part| part.join().unwrap());
        done.flatten().collect()
    })
}

/// The rules for everybody who has nothing else.
pub const EVERYBODY: [(&str, Sex); 2] = [("Women", Sex::Female), ("Men", Sex::Male)];

pub fn read(json: &[u8]) -> Result<Rules, String> {
    let json = json.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(json);
    let rules: Rules = serde_json::from_slice(json).map_err(|e| e.to_string())?;
    if let Some(preset) = rules.player.as_ref().filter(|preset| !is_fine(preset)) {
        let why = "has a name as if it were for children. Such looks are never given";
        return Err(format!("Your character: \"{preset}\" {why}."));
    }
    if !rules.shares.is_fine() {
        return Err("A share is not from 0 to 100.".into());
    }
    let mut names = HashSet::new();
    if rules.everybody {
        names.extend(EVERYBODY.map(|(name, _)| name));
    }
    for Rule {
        name,
        who,
        except,
        presets,
        skins,
        paints,
        chance,
        color,
        stay,
        shapes: _,
        source: _,
        splits: _,
    } in &rules.rules
    {
        if !names.insert(name.as_str()) {
            return Err(format!("Two rules have the name \"{name}\"."));
        }
        // Both engines refuse a file with such texts, and then the game does not start.
        let both = || [who].into_iter().chain(except);
        let lists = both().flat_map(|w| [&w.races, &w.classes, &w.factions, &w.keywords]);
        let mut exact = lists.flatten().chain([name]);
        let mut looks = presets.iter().chain(skins).chain(paints);
        if exact.any(|t| t.trim() != t || t.is_empty()) || looks.any(|l| l.trim().is_empty()) {
            let why = "has an empty name in it, or one with a space at its start or end";
            return Err(format!("The rule \"{name}\" {why}."));
        }
        let all = || GROUPS.iter().map(|(name, _)| *name).chain(race_groups());
        let unknown = |group: &&String| !all().any(|name| name.eq_ignore_ascii_case(group));
        if let Some(group) = both().flat_map(|who| &who.groups).find(unknown) {
            let all = all().collect::<Vec<_>>().join("\", \"");
            let why = format!("there is no group \"{group}\". There are \"{all}\"");
            return Err(format!("The rule \"{name}\": {why}."));
        }
        let mut tags = both().flat_map(|who| &who.tags);
        if let Some(tag) = tags.find(|tag| !tags::is_one(tag)) {
            return Err(format!("The rule \"{name}\": there is no tag \"{tag}\"."));
        }
        let mut looks = presets.iter().chain(skins).chain(paints);
        if let Some(look) = looks.find(|look| !is_fine(look)) {
            let why = "has a name as if it were for children. Such looks are never given";
            return Err(format!("The rule \"{name}\": \"{look}\" {why}."));
        }
        if *stay && presets.iter().chain(skins).chain(paints).next().is_some() {
            let why = "gives something, and leaves the same people as they are";
            return Err(format!("The rule \"{name}\" {why}."));
        }
        if !(1..=100).contains(chance) {
            let why = "has a chance that is not from 1 to 100";
            return Err(format!("The rule \"{name}\" {why}."));
        }
        let digits = |color: &str| {
            let digits = color.strip_prefix('#').unwrap_or_default();
            digits.len() == 6 && digits.chars().all(|c| c.is_ascii_hexdigit())
        };
        if color.as_ref().is_some_and(|color| !digits(color)) {
            let why = "has a color that is not like #7A1F1F";
            return Err(format!("The rule \"{name}\" {why}."));
        }
    }
    Ok(rules)
}

/// No name as if it were for children. Others are never given to anybody.
pub fn is_fine(look: &str) -> bool {
    !is_for_children(look) && !childish(look)
}

/// Puts the names in for those with a `*` at the end. One that fits nothing stays, so that it is
/// named as missing.
pub fn fill_in(names: &mut Vec<String>, known: &[&Item]) {
    let mut all: Vec<String> = Vec::new();
    for name in names.drain(..) {
        let mut found = meant(&name, known);
        if found.is_empty() {
            found.push(name);
        }
        add(&mut all, found);
    }
    *names = all;
}

/// All that `Name*` or `*/kind` means. Nothing without a `*`.
fn meant(name: &str, known: &[&Item]) -> Vec<String> {
    let start = name.strip_suffix('*').map(str::to_lowercase);
    // Its own name can end like this too.
    if start.is_some() && known.iter().any(|item| item.name == name) {
        return vec![name.into()];
    }
    let kind = name.strip_prefix("*/");
    let fits = |item: &&&Item| match (&start, kind) {
        (Some(start), _) => item.name.to_lowercase().starts_with(start),
        (None, Some(kind)) => item.about.is(kind),
        _ => false,
    };
    let found = known.iter().filter(fits);
    found.map(|item| item.name.clone()).collect()
}

fn add(all: &mut Vec<String>, more: Vec<String>) {
    for name in more {
        if !all.contains(&name) {
            all.push(name);
        }
    }
}

/// Upper and lower case do not count, as in the game.
pub fn lists(names: &[String], name: &str) -> bool {
    names.iter().any(|n| n.eq_ignore_ascii_case(name))
}

/// If the game picks the race of an NPC from several others, they can differ. Then it has no sex
/// here, but each of the others has one.
pub fn sex(game: &Game, npc: &Npc) -> Option<Sex> {
    let all = game.sources(npc, Part::Traits);
    let first = all.first()?.female;
    let sex = if first { Sex::Female } else { Sex::Male };
    all.iter().all(|npc| npc.female == first).then_some(sex)
}

/// The adults that both engines care about, so no animals and dragons. Records for a test or a voice are left out.
pub fn people(game: &Game) -> Vec<&Npc> {
    let adults: Adults = game.adults().map(|npc| (npc.id, npc)).collect();
    let person = Who {
        keywords: vec!["ActorTypeNPC".into()],
        ..Who::default()
    };
    let all: Vec<_> = game.adults().filter(|npc| person.fits(game, npc)).collect();
    let is_nobody = |npc: &&Npc| tags::is_nobody(game, &Person::new(game, &adults, npc, None));
    let nobodies = in_parallel(&all, is_nobody);
    let all = all.into_iter().zip(nobodies);
    all.filter_map(|(npc, is_nobody)| (!is_nobody).then_some(npc))
        .collect()
}

/// UBE is a body of its own, with its own races. Presets, skins and paints for other bodies do not
/// fit it. The names of the races are as in the scripts of several mods for UBE, read on 2026-12-30.
pub fn is_ube(game: &Game, npc: &Npc) -> bool {
    is_of_race(game, npc, |race| race.starts_with("00ube_"))
}

/// They get no shape by chance, as with the settings that OBody NG 5.3.3 comes with. OSkin NG 1.3.0
/// gives them a skin.
fn is_old(game: &Game, npc: &Npc) -> bool {
    is_of_race(game, npc, |race| race.starts_with("elderrace"))
}

impl Rules {
    /// If this is somebody old who keeps their shape, unless the user chose one for them.
    pub fn is_too_old(&self, game: &Game, npc: &Npc) -> bool {
        let tags = self.tags.get(&npc.id);
        !self.old && (is_old(game, npc) || tags.is_some_and(|tags| tags.old.is_some()))
    }
}

/// Whoever only may be of it counts too.
fn is_of_race(game: &Game, npc: &Npc, test: impl Fn(&str) -> bool) -> bool {
    let races = game.sources(npc, Part::Traits).into_iter();
    let mut races = races.filter_map(|npc| game.race(npc.race?));
    races.any(|race| test(&race.editor_id.to_lowercase()))
}

impl Rule {
    /// Only for NPCs from `Game::adults`, so that no rule can be about a child.
    pub fn is_for(&self, game: &Game, npc: &Npc) -> bool {
        // Whoever only may be one of those is left out too.
        let left_out = |who: &Who| any(who.lists(game, npc)) != Some(false);
        self.who.fits(game, npc) && !self.except.as_ref().is_some_and(left_out)
    }
}

impl Who {
    pub fn fits(&self, game: &Game, npc: &Npc) -> bool {
        self.may_fit(game, npc) == Some(true)
    }

    /// `None` for a maybe.
    pub fn may_fit(&self, game: &Game, npc: &Npc) -> Fits {
        all(self.lists(game, npc))
    }

    /// For each list that has something in it, if the NPC is on it. If the game picks from several
    /// others, it can be true for only some of them.
    fn lists(&self, game: &Game, npc: &Npc) -> Vec<Fits> {
        let one_of = |list: &[String], ids: &[Id]| {
            let name = |id: &Id| match game.race(*id) {
                Some(race) => Some(race.editor_id.as_str()),
                None => game.other(*id).map(|other| other.editor_id.as_str()),
            };
            ids.iter().filter_map(name).any(|name| lists(list, name))
        };
        let of =
            |part, test: &dyn Fn(&Npc) -> bool| each(&game.sources(npc, part), |npc| test(npc));
        let of_race = |npc: &Npc| {
            let race = npc.race.and_then(|id| game.race(id));
            race.is_some_and(|race| one_of(&self.keywords, &race.keywords))
        };
        let sex = self
            .sex
            .map(|sex| of(Part::Traits, &|npc| npc.female == (sex == Sex::Female)));
        let list = |list: &[String], test: &dyn Fn() -> Fits| (!list.is_empty()).then(test);
        let all = [
            sex,
            list(&self.races, &|| {
                of(Part::Traits, &|npc| {
                    one_of(&self.races, npc.race.as_slice())
                })
            }),
            list(&self.voices, &|| {
                of(Part::Traits, &|npc| {
                    one_of(&self.voices, npc.voice.as_slice())
                })
            }),
            list(&self.factions, &|| {
                of(Part::Factions, &|npc| one_of(&self.factions, &npc.factions))
            }),
            // One that is not in this game fits nobody, and not everybody.
            list(&self.groups, &|| {
                let by_faction = of(Part::Factions, &|npc| {
                    one_of(&self.of_groups, &npc.factions)
                });
                let by_race = of(Part::Traits, &|npc| {
                    one_of(&self.of_races, npc.race.as_slice())
                });
                any([by_faction, by_race])
            }),
            (!self.tags.is_empty() || self.only.is_some()).then(|| {
                let only = self.only.as_ref();
                Some(only.is_some_and(|only| only.contains(&npc.id)))
            }),
            list(&self.keywords, &|| {
                any([
                    of(Part::Keywords, &|npc| one_of(&self.keywords, &npc.keywords)),
                    of(Part::Traits, &of_race),
                    self.given.get(&npc.id).copied().unwrap_or(Some(false)),
                ])
            }),
            list(&self.classes, &|| {
                Some(one_of(&self.classes, npc.class.as_slice()))
            }),
            list(&self.plugins, &|| {
                let home = game.home(npc.id);
                Some(home.is_some_and(|home| lists(&self.plugins, &home.name)))
            }),
            list(&self.npcs, &|| {
                let id = game.text_id(npc.id);
                Some(lists(&self.npcs, &npc.editor_id) || lists(&self.npcs, &id))
            }),
        ];
        all.into_iter().flatten().collect()
    }
}
