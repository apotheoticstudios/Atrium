//! The rules of the user, and who wears what because of them.
use crate::combine::{BODY, Made, SHIELD};
use crate::covers::Bare;
use crate::everyone::Auto;
use crate::fit::{Fit, Meshes};
use crate::general::{self, General, Shares};
use crate::kinds::{
    Decided, For, Kind, Kinds, Main, OF_THE_GAME, bodies, is_creature, is_for_people,
};
use crate::person::{
    Adults, Fits, Person, all, any, can_follow, each, same, several_records, without,
};
use crate::spid::What;
use crate::suits::{self, Rank, Suits};
use crate::types::OWNERS;
use crate::{combine, everyone, groups, leaders, skypatcher, spid, tags};
use atrium_plugins::{Armor, Game, Id, Npc, Outfit, Part, Race, Users, childish};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::thread;

mod crowds;

/// From top to bottom, but rules with an outfit for people that they name come before all others.
/// The first rule with an outfit that fits an NPC counts, and so for the night. Of the pieces it
/// gets one from each rule that fits, if there is room for it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rules {
    pub rules: Vec<Rule>,
    /// What type the clothes of a mod are, or one thing, if the user knows better. `null` is for
    /// nobody.
    #[serde(default)]
    pub clothes: Decided,
    /// Mods that count as new, so that all others get their clothes too, although some people wear
    /// them already.
    #[serde(default)]
    pub also: Vec<String>,
    #[serde(default)]
    pub people: People,
    /// A rule for mods or for all of them only takes clothes that cover more of the body than they
    /// leave bare. What a rule names, it gives anyway.
    #[serde(default)]
    pub covered: bool,
    /// Merchants sell what people wear, if SkyPatcher is there.
    #[serde(default)]
    pub sold: bool,
    /// For all whom no rule is about.
    #[serde(default)]
    pub general: Option<General>,
    /// How often the user wanted something else for one person.
    #[serde(default)]
    pub turns: BTreeMap<String, usize>,
    /// What that has found out about people.
    #[serde(skip)]
    pub shares: Option<Shares>,
    #[serde(skip)]
    pub kept: HashMap<Id, &'static str>,
    #[serde(skip)]
    pub crowd: HashMap<Id, (bool, Id)>,
}

/// What the user has decided about people. It is the same in the rules of `looks`.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct People {
    /// They get nothing, whatever the rules say. Like `0x1A696~Skyrim.esm`. One whose plugin is
    /// gone stays in the list, and that is no problem.
    pub never: Vec<String>,
    /// If the rules are also about those who can follow the player. SPID puts on what it gave at
    /// each start of the game, so they do not keep what the player gave them.
    pub followers: bool,
    /// What the user knows better about somebody.
    pub tags: tags::Corrections,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    pub name: String,
    #[serde(default)]
    pub who: Who,
    /// Whoever fits one of these lists is left out.
    #[serde(default)]
    pub except: Who,
    /// How many of 100 the rule is about. It is always the same ones, and the others get what a
    /// later rule gives.
    #[serde(default = "all_of_them")]
    pub chance: u8,
    /// Each NPC always gets the same one of them. EditorIDs, or like `0x800~Mod.esp`. A single
    /// piece counts as one, with shoes of its mod.
    #[serde(default)]
    pub outfits: Vec<String>,
    /// Plugins, or single pieces like in `pieces`. Each NPC gets an outfit that is made of them.
    #[serde(default)]
    pub combine: Vec<String>,
    /// Outfits and pieces of these mods, but only of the type that fits. `*` is all that nobody
    /// wears yet, and what is made for some people only goes to them then.
    #[serde(default)]
    pub mods: Vec<String>,
    /// The first of these types that the mods have, such as `light/elven`. Without any, the type
    /// that a person wears now.
    #[serde(default)]
    pub kinds: Vec<Kind>,
    /// The rule goes by `mods` and `kinds`.
    #[serde(skip)]
    pub by_kind: bool,
    /// For the night, also one of them.
    #[serde(default)]
    pub sleep_outfits: Vec<String>,
    /// Single things besides the outfit, such as a cloak, a ring or a weapon. One of them.
    #[serde(default)]
    pub pieces: Vec<String>,
    /// Also those who get an outfit from another mod.
    #[serde(default)]
    pub over_others: bool,
    /// Those who wear the same now get the same: the guards of a hold, or an army. The two armies
    /// never look alike.
    #[serde(default)]
    pub uniform: bool,
    #[serde(skip)]
    pub auto: Auto,
}

impl Rule {
    /// If this is an outfit that somebody chose for one person.
    pub fn is_choice(&self) -> bool {
        self.who.is_personal() && !(self.outfits.is_empty() && self.combine.is_empty())
    }
}

fn all_of_them() -> u8 {
    100
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Sex {
    Female,
    Male,
}

/// The same as in `looks`, and more. An NPC must fit each list that has something in it.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Who {
    pub sex: Option<Sex>,
    pub races: Vec<String>,
    pub classes: Vec<String>,
    pub factions: Vec<String>,
    pub keywords: Vec<String>,
    /// Groups of factions with a name, such as "Bandits". See `groups.rs`.
    pub groups: Vec<String>,
    /// What people are, such as `cook`. One of each kind, such as work and origin, must fit. See
    /// `tags.rs`.
    pub tags: Vec<String>,
    /// The type of clothes that they have now.
    pub wears: Vec<Kind>,
    /// Somebody with a name whose clothes nobody else has.
    pub own_look: bool,
    /// The NPCs that these plugins bring.
    pub plugins: Vec<String>,
    pub npcs: Vec<String>,
}

impl Who {
    /// If this is only about people that it names, one by one.
    pub fn is_personal(&self) -> bool {
        let lists = [
            &self.races,
            &self.classes,
            &self.factions,
            &self.keywords,
            &self.groups,
            &self.tags,
            &self.plugins,
        ];
        !self.npcs.is_empty()
            && lists.iter().all(|list| list.is_empty())
            && self.wears.is_empty()
            && self.sex.is_none()
            && !self.own_look
    }

    /// If the user says that this is for ghosts and so on, or for just these people.
    fn names_beings(&self) -> bool {
        let is_being = |tag: &String| tags::kind_of(tag) == Some("being");
        !self.npcs.is_empty() || !self.races.is_empty() || self.tags.iter().any(is_being)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Named {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Serialize)]
pub struct Known {
    #[serde(flatten)]
    pub named: Named,
    /// Of the same person, for a battle and so on.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub other_records: Vec<String>,
    /// Which picture fits. Nothing if the game decides it, as for many bandits.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub woman: Option<bool>,
    /// The first one that they are in, whatever rule they have.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group: Option<&'static str>,
    /// Where they live, if a rule for that is about them.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub town: Option<&'static str>,
}

/// The names for people that everybody knows, with their factions in this game, and the towns.
pub struct Groups([Vec<(&'static str, Vec<Id>)>; 2]);

impl Groups {
    pub fn new(game: &Game) -> Groups {
        let factions = |name| groups::factions(game, name).unwrap_or_default();
        Groups([&groups::GROUPS[..], &groups::TOWNS].map(|all| {
            let all = all.iter().map(|(name, _)| (*name, factions(name)));
            all.collect()
        }))
    }

    /// An innkeeper is also one of the townspeople, but only the first one counts.
    pub fn first(&self, person: &Person) -> Option<&'static str> {
        first_of(&self.0[0], person)
    }

    pub fn town(&self, person: &Person) -> Option<&'static str> {
        let group = self.first(person);
        let is_one = group.is_none_or(|group| groups::OF_A_TOWN.contains(&group));
        is_one.then(|| first_of(&self.0[1], person)).flatten()
    }
}

fn first_of(all: &[(&'static str, Vec<Id>)], person: &Person) -> Option<&'static str> {
    let member = |id: &Id| person.belongs_to(*id) == Some(true);
    let mut all = all.iter();
    let first = all.find(|(_, factions)| factions.iter().any(member));
    first.map(|(name, _)| *name)
}

#[derive(Debug, Serialize)]
pub struct Dressed {
    #[serde(flatten)]
    pub npc: Known,
    pub editor_id: String,
    pub rule: String,
    pub what: What,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub now: Option<Named>,
    pub gets: Got,
    /// The game makes several people of this one, and some of them get one of these instead.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub or: Vec<Got>,
    /// The shield and the weapons of the outfit that it had before.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub keeps: Vec<Named>,
    /// What may be in the way in the game, such as rules of others that fit by chance.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub unless: Vec<String>,
    /// The rule has something else for this one too, for `turns`.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub more: bool,
    /// In how many of 100 cases it gets this, at most, because other mods roll dice before.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chance: Option<u8>,
}

#[derive(Debug, Serialize)]
pub struct Got {
    #[serde(flatten)]
    pub named: Named,
    /// Of an outfit that we made, because only our plugin has that one.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub pieces: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct Item {
    #[serde(flatten)]
    pub named: Named,
    /// Where it is worn, or `weapon`.
    place: &'static str,
}

#[derive(Debug, Serialize)]
pub struct NotDressed {
    #[serde(flatten)]
    pub npc: Known,
    pub rule: String,
    pub what: What,
    pub why: String,
}

#[derive(Debug, Default, Serialize)]
pub struct Plan {
    /// Of single rules and plugins, for the user to read.
    pub problems: Vec<String>,
    /// The plugins that the rules name and that are not active.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub gone: Vec<Gone>,
    pub npcs: Vec<Dressed>,
    /// Those who a rule is about, but who keep what they have.
    pub not: Vec<NotDressed>,
    /// How many of each group are in neither list although they change, because the game makes them
    /// from others who are there.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub as_picked: BTreeMap<String, usize>,
    /// What stays away because it covers too little, if the user wants that.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub bare: Vec<Bare>,
    /// What the sliders do.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub general: Option<Shares>,
    /// Each piece of what somebody gets, by the ID of the outfit.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub looks: BTreeMap<String, Vec<Item>>,
    /// Who gets something else than from the files that are in Data now, and the name of the outfit
    /// that they had from those. `None` if there are no such files.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub changes: Option<BTreeMap<String, Option<String>>>,
    /// How many shops sell some of it, if the user wants that.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shops: Option<usize>,
    /// NPCs that are children, or may be.
    pub left_out: usize,
    /// The plugin with the outfits that were made of single pieces, if there are any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plugin: Option<Ours>,
    /// The files for SPID.
    #[serde(skip)]
    pub first: String,
    #[serde(skip)]
    pub last: String,
}

#[derive(Debug, Serialize)]
pub struct Gone {
    /// Only this one, in the way that `idle` says it.
    needs: [String; 1],
    /// The names of the rules that wait for it.
    rules: BTreeSet<String>,
}

#[derive(Debug, Serialize)]
pub struct Ours {
    pub name: &'static str,
    pub outfits: usize,
    /// It has to be active, and to load after these. Without one of them the game does not start.
    pub needs: Vec<String>,
    #[serde(skip)]
    pub bytes: Vec<u8>,
}

/// A rule with IDs.
pub struct Found<'a> {
    pub outfits: Vec<Id>,
    /// The pieces that outfits are made of.
    pub combine: Vec<Id>,
    /// Those of them that somebody picked by hand.
    pub named: Vec<Id>,
    sleep_outfits: Vec<Id>,
    pieces: Vec<Id>,
    who: Group<'a>,
    except: Group<'a>,
    /// Only of a rule for uniforms.
    armies: Vec<Id>,
    /// What decides for these clothes whom they suit, see `suits::places`.
    places: u64,
    pub kinds: &'a Kinds,
    pub rule: &'a Rule,
}

/// NPCs that have something in common. A name that is not found stays as `None` and fits nobody,
/// or a rule for a faction of a mod that is gone would become one for everybody.
struct Group<'a> {
    /// Races, classes, factions, and the factions of groups.
    forms: [Vec<Option<Id>>; 4],
    keywords: Vec<String>,
    npcs: Vec<Option<Id>>,
    kinds: &'a Kinds,
    who: &'a Who,
}

impl Group<'_> {
    /// For each list that has something in it, if the person is on it.
    fn lists(&self, game: &Game, person: &Person) -> Vec<Fits> {
        fn one<T>(list: &[T], test: impl Fn(&T) -> Fits) -> Option<Fits> {
            (!list.is_empty()).then(|| any(list.iter().map(test)))
        }
        let has = |id: &Option<Id>| id.map_or(Some(false), |id| person.has(id, without(game, id)));
        // Not its template, because many are made from the same one.
        let is_one = |test: &dyn Fn(Id) -> bool| {
            let those = person.who.iter().filter(|(id, _)| test(*id));
            any(those.map(|(_, fits)| *fits))
        };
        let is = |id: &Option<Id>| is_one(&|own| *id == Some(own));
        let is_from = |name: &String| {
            is_one(&|own| game.home(own).is_some_and(|home| same(name, &home.name)))
        };
        let sex = self.who.sex.map(|sex| {
            let female = person.is_female();
            female.map(|female| female == (sex == Sex::Female))
        });
        let wears = |kind: &Kind| {
            let kinds = self.kinds;
            each(&person.inventory, |npc| {
                let worn = npc.outfit.and_then(|id| kinds.worn(id));
                worn.is_some_and(|main| kind.takes(Kind::of(main)))
            })
        };
        let own_look = self.who.own_look;
        let own_look = own_look.then(|| Some(self.kinds.has_own_look(game, person)));
        let [races, classes, factions, groups] = &self.forms;
        let forms = [races, classes, factions].map(|ids| one(ids, has));
        let is_member = |id: &Option<Id>| id.map_or(Some(false), |id| person.belongs_to(id));
        let tags = (!self.who.tags.is_empty())
            .then(|| Some(self.kinds.about(game, person).0.fit(&self.who.tags)));
        let others = [
            one(groups, is_member),
            one(&self.keywords, |name| person.is_called(name)),
            tags,
            one(&self.who.plugins, is_from),
            one(&self.npcs, is),
            one(&self.who.wears, wears),
            own_look,
            sex,
        ];
        forms.into_iter().chain(others).flatten().collect()
    }
}

impl Found<'_> {
    /// How well a thing fits these. A rule that names it gives it anyway, so then it is no matter.
    pub fn fit<'a>(
        &self,
        game: &Game,
        wearers: impl Iterator<Item = (&'a Race, bool)>,
        thing: Id,
    ) -> Fit {
        if !self.rule.by_kind {
            return Fit::Good;
        }
        let is_skimpy = self.rule.kinds.iter().any(|kind| kind.skimpy);
        let fits = wearers.map(|(race, female)| {
            match is_skimpy || self.kinds.covers(game, thing, female) {
                true => fit(
                    &self.kinds.meshes,
                    game,
                    [(race, female)].into_iter(),
                    thing,
                ),
                false => Fit::Bare,
            }
        });
        fits.max().unwrap_or_default()
    }

    /// What suits this person, of what this rule has. All with a uniform get the same.
    pub fn suits(&self, game: &Game, person: &Person) -> Suits {
        let own = || self.kinds.about(game, person).1;
        let suits = self.rule.auto.suits.unwrap_or_else(own);
        suits.among(self.places)
    }

    /// Those of these things that suit the best, if the rule leaves that to the tool.
    pub fn best_for<T>(
        &self,
        game: &Game,
        suits: Suits,
        things: Vec<T>,
        id: impl Fn(&T) -> Id,
    ) -> Vec<T> {
        suits::best_of((game, self.rule, self.kinds), suits, things, id)
    }

    fn things(&self, what: What) -> &[Id] {
        match what {
            What::Outfit => &self.outfits,
            What::Sleep => &self.sleep_outfits,
            What::Piece => &self.pieces,
        }
    }

    /// The outfits below a cloak or a hat that was picked with them.
    // shortcut: not those that the tool chooses, that needs one look at each for all who are alike.
    pub fn under(&self, game: &Game) -> &[Id] {
        match !self.rule.by_kind && self.named.iter().any(|id| self.is_over(game, id)) {
            true => &self.outfits,
            false => &[],
        }
    }

    fn is_over(&self, game: &Game, id: &Id) -> bool {
        let armor = game.armor(*id).filter(|_| self.named.contains(id));
        armor.is_some_and(|armor| armor.slots & combine::BODY == 0)
    }

    /// With a cloak or a hat that was picked for it.
    fn has_over(&self, game: &Game, outfit: Id) -> bool {
        let outfit = game.outfit(outfit).filter(|_| !self.rule.by_kind);
        outfit.is_some_and(|outfit| outfit.items.iter().any(|id| self.is_over(game, id)))
    }

    pub fn is_under(&self, game: &Game, outfit: Option<Id>) -> bool {
        outfit.is_some_and(|outfit| self.under(game).contains(&outfit))
    }

    pub fn gives_outfits(&self) -> bool {
        !self.outfits.is_empty() || !self.combine.is_empty()
    }

    fn gives(&self, what: What) -> bool {
        !self.things(what).is_empty() || what == What::Outfit && self.gives_outfits()
    }

    /// `id` is the one that the game picked, or the NPC itself. Its chance counts.
    pub fn fits(&self, game: &Game, person: &Person, id: Id) -> bool {
        let auto = &self.rule.auto;
        let is_theirs = |owner| match owner {
            // Then it is in `only`, because the game may pick this one for somebody else.
            For::One(_) => true,
            _ => self.kinds.is_for(game, owner, person),
        };
        let by_itself = self.rule.by_kind || auto.share.is_some();
        auto.only.as_ref().is_none_or(|only| only.contains(&id))
            && auto.owner.is_none_or(is_theirs)
            && all(self.who.lists(game, person)) == Some(true)
            && any(self.except.lists(game, person)) == Some(false)
            && by_chance(&game.text_id(id), &self.rule.name) % 100 < u64::from(self.rule.chance)
            && !(by_itself && self.is_left_alone(game, person))
    }

    /// If this one is no human, or a ghost and so on that the rule does not name.
    fn is_left_alone(&self, game: &Game, person: &Person) -> bool {
        let is_being = || self.kinds.about(game, person).0.being.is_some();
        is_creature(game, person) || !self.rule.who.names_beings() && is_being()
    }

    /// If only `own_look` in `except` keeps this one out.
    fn spares(&self, game: &Game, person: &Person) -> bool {
        let except = self.except.lists(game, person);
        self.rule.except.own_look
            && self.kinds.has_own_look(game, person)
            && except.iter().filter(|fits| **fits != Some(false)).count() == 1
            && all(self.who.lists(game, person)) == Some(true)
    }

    fn army(&self, person: &Person) -> Option<Id> {
        let mut armies = self.armies.iter().copied();
        armies.find(|id| person.has(*id, Some(false)) != Some(false))
    }

    /// How often the user wanted something else for this one. A uniform is not for one alone.
    pub fn turn(&self, person: &Person) -> usize {
        let turn = self.kinds.turns.get(&person.npc.id);
        let turn = turn.filter(|_| !self.rule.uniform && self.gives_outfits());
        turn.copied().unwrap_or(0)
    }

    /// Who gets the same: this person, or all with the same uniform. That is the army, or what
    /// they wear on the body now, because helmets differ in one hold.
    pub fn chooses_for(&self, game: &Game, person: &Person) -> String {
        if !self.rule.uniform {
            return game.text_id(person.npc.id);
        }
        if let Some(army) = self.army(person) {
            return game.text_id(army);
        }
        let outfit = person.outfit().and_then(|id| game.outfit(id));
        let bodies = outfit.map_or(Vec::new(), |outfit| bodies(game, outfit));
        let bodies: BTreeSet<_> = bodies.iter().map(|armor| game.text_id(armor.id)).collect();
        bodies.into_iter().collect::<Vec<_>>().join(",")
    }
}

/// The mods of which a rule would give something that has no mesh.
fn missing(game: &Game, found: &[Found], npcs: &[Somebody]) -> Vec<String> {
    let races = npcs.iter().flat_map(|npc| npc.person.races(game));
    let races: BTreeMap<_, _> = races.map(|race| (race.id, race)).collect();
    let things = found.iter().flat_map(|rule| {
        let all = [
            &rule.outfits,
            &rule.sleep_outfits,
            &rule.pieces,
            &rule.combine,
        ];
        all.into_iter().flatten()
    });
    let things: BTreeSet<_> = things.collect();
    let mut mods: BTreeMap<&str, BTreeSet<Id>> = BTreeMap::new();
    for thing in things {
        for (race, sex) in races
            .values()
            .flat_map(|race| [(race, false), (race, true)])
        {
            for armor in lacks(game, race, sex, *thing) {
                let home = game.home(armor.id).map_or("", |home| &home.name);
                mods.entry(home).or_default().insert(armor.id);
            }
        }
    }
    let told = mods.into_iter().map(|(name, pieces)| {
        let first = pieces.first().map(|id| named(game, *id).name);
        format!(
            "Meshes are missing for {} of the pieces of {name}, such as {}. Nobody gets what would \
             be invisible. Is the mod installed completely?",
            pieces.len(),
            first.unwrap_or_default()
        )
    });
    told.collect()
}

pub struct Others {
    pub spid: Vec<spid::Line>,
    pub skypatcher: Vec<skypatcher::Line>,
    /// This version of SPID can roll dice that always fall the same way for the same person.
    pub dice: bool,
    /// The lines with dice of our files that are there now.
    pub shares: Vec<spid::Share>,
}

fn title(id: String, name: &str, editor_id: &str) -> Named {
    let names = [name, editor_id, &id];
    let name = names.iter().find(|name| !name.is_empty());
    let name = name.map_or_else(String::new, |name| name.to_string());
    Named { id, name }
}

/// An outfit, a piece or a weapon.
pub fn named(game: &Game, id: Id) -> Named {
    let outfit = || game.outfit(id).map(|outfit| ("", &*outfit.editor_id));
    let armor = || {
        game.armor(id)
            .map(|armor| (&*armor.name, &*armor.editor_id))
    };
    let other = || {
        game.other(id)
            .map(|other| (&*other.name, &*other.editor_id))
    };
    let (name, editor_id) = outfit().or_else(armor).or_else(other).unwrap_or_default();
    // One of ours has no better name than what it is made of.
    let ours = game.outfit(id).filter(|_| combine::is_ours(game, id));
    let ours = ours.map(|outfit| {
        let pieces = outfit
            .items
            .iter()
            .map(|id| crate::choices::piece(game, *id));
        pieces.collect::<Vec<_>>().join(", ")
    });
    title(game.text_id(id), ours.as_deref().unwrap_or(name), editor_id)
}

/// The plugin that this name needs, if it is not active. `Plan::gone` tells that.
pub fn absent<'a>(game: &Game, name: &'a str) -> Option<&'a str> {
    let plugin = name.split_once('~').map_or(name, |(_, plugin)| plugin);
    let plugin = Some(plugin.trim()).filter(|plugin| is_plugin(plugin))?;
    game.plugin(plugin).is_none().then_some(plugin)
}

/// What the rules wait for, from the list as it was written.
pub fn gone(game: &Game, rules: &Value) -> Vec<Gone> {
    fn texts<'a>(value: &'a Value, all: &mut Vec<&'a str>) {
        match value {
            Value::String(text) => all.push(text),
            Value::Array(values) => values.iter().for_each(|value| texts(value, all)),
            Value::Object(fields) => {
                let fields = fields.iter().filter(|(key, _)| *key != "name");
                fields.for_each(|(_, value)| texts(value, all));
            }
            _ => (),
        }
    }
    let mut gone: BTreeMap<String, Gone> = BTreeMap::new();
    for rule in rules.as_array().into_iter().flatten() {
        let mut all = Vec::new();
        texts(rule, &mut all);
        for plugin in all.into_iter().filter_map(|name| absent(game, name)) {
            let one = gone.entry(plugin.to_lowercase()).or_insert_with(|| Gone {
                needs: [plugin.into()],
                rules: BTreeSet::new(),
            });
            one.rules.extend(rule["name"].as_str().map(str::to_string));
        }
    }
    gone.into_values().collect()
}

/// Why nobody finds a thing with this name, in a plugin that is there.
pub fn not_there(what: &str, name: &str) -> String {
    match name.split_once('~') {
        Some((_, plugin)) => format!("{plugin} no longer has the {what} that you chose."),
        _ => format!("The {what} {name} is not there."),
    }
}

fn got(game: &Game, thing: Id) -> Got {
    let ours = game.outfit(thing).filter(|_| combine::is_ours(game, thing));
    let pieces = ours.into_iter().flat_map(|outfit| &outfit.items);
    Got {
        named: named(game, thing),
        pieces: pieces.map(|id| game.text_id(*id)).collect(),
    }
}

/// All that is in an outfit, also what the game may pick for it, or the thing itself.
fn items(game: &Game, thing: Id) -> Vec<Item> {
    let all = game.outfit(thing).map_or(vec![thing], |o| o.items.clone());
    let all: BTreeSet<_> = all.iter().flat_map(|id| game.things(*id)).collect();
    let items = all.into_iter().filter_map(|id| {
        let armor = game
            .armor(id)
            .map(|armor| crate::choices::place(armor.slots));
        let place = armor.or_else(|| game.weapon(id).map(|_| "weapon"))?;
        let named = named(game, id);
        Some(Item { named, place })
    });
    let mut items: Vec<_> = items.collect();
    items.sort_by_key(|item| item.place != "body");
    items
}

/// If this is the name of a plugin and not of a thing.
pub fn is_plugin(name: &str) -> bool {
    let ending = name.rsplit_once('.').map_or("", |(_, ending)| ending);
    !name.contains('~') && ["esp", "esm", "esl"].iter().any(|e| same(e, ending))
}

/// Why nobody should get this piece.
pub fn is_no_piece(game: &Game, id: Id) -> Option<&'static str> {
    let thing = named(game, id);
    let editor_id = match (game.armor(id), game.weapon(id)) {
        (Some(armor), _) => &armor.editor_id,
        (_, Some(weapon)) => &weapon.editor_id,
        _ => return Some("is not there"),
    };
    if childish(editor_id) || childish(&thing.name) {
        return Some("is for children");
    }
    (!game.can_have(id)).then_some("is nothing that people can have")
}

/// Why nobody should get this outfit.
pub fn is_unfit(game: &Game, outfit: &Outfit) -> Option<&'static str> {
    let pieces = || armors(game, outfit);
    if childish(&outfit.editor_id) || pieces().any(|a| childish(&a.editor_id) || childish(&a.name))
    {
        return Some("is for children");
    }
    // SPID would give it, and the NPC would stand there naked.
    outfit.items.is_empty().then_some("is empty")
}

/// If this is one for a rule that only names its plugin.
pub fn can_give(game: &Game, outfit: &Outfit) -> bool {
    is_unfit(game, outfit).is_none() && !is_bare(game, outfit) && is_for_people(game, outfit)
}

fn outfits_of(game: &Game, plugin: &str) -> Vec<Id> {
    let own = game.outfits().filter(|outfit| {
        let home = game.home(outfit.id);
        home.is_some_and(|home| home.name == plugin) && can_give(game, outfit)
    });
    let mut own: Vec<_> = own.map(|outfit| outfit.id).collect();
    own.sort();
    own
}

/// The pieces of an outfit, also those that the game may pick for it.
pub fn armors<'a>(game: &'a Game, outfit: &Outfit) -> impl Iterator<Item = &'a Armor> {
    let things = outfit.items.iter().flat_map(|id| game.things(*id));
    things.filter_map(|id| game.armor(id))
}

/// If no piece is for the body.
fn is_bare(game: &Game, outfit: &Outfit) -> bool {
    armors(game, outfit).all(|armor| armor.slots & BODY == 0)
}

/// People who can wear clothes, not animals, not faces for a menu, and not the dolls in the houses
/// of the player.
pub fn is_somebody(game: &Game, person: &Person) -> bool {
    let is_doll = |name: &str| {
        let name = name.to_lowercase();
        ["mannequin", "manakin"]
            .iter()
            .any(|one| name.contains(one))
    };
    !person.npc.preset
        && !tags::is_nobody(game, person)
        && person.is_called("actortypenpc") == Some(true)
        && !is_doll(&person.npc.editor_id)
        && !person
            .races(game)
            .iter()
            .any(|race| is_doll(&race.editor_id))
}

/// The game picks another NPC for this one each time, and that one brings its outfit.
pub fn is_placeholder(game: &Game, npc: &Npc) -> bool {
    npc.takes(Part::Inventory) && !game.picks(npc).is_empty()
}

/// The same NPC gets the same outfit, also after a change of the rule, if the outfit is still
/// in it. FNV-1a, because the one of Rust may change. The last step mixes it once more, or two
/// rules with names that are alike would choose the same people.
pub fn by_chance(npc: &str, outfit: &str) -> u64 {
    let bytes = npc.bytes().chain([0]).chain(outfit.bytes());
    let hash = bytes.fold(0xcbf2_9ce4_8422_2325, |hash: u64, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3)
    });
    let hash = (hash ^ hash >> 32).wrapping_mul(0xd6e8_feb8_6659_fd93);
    hash ^ hash >> 32
}

/// The same for all records of one person.
pub fn first_record(records: &HashMap<Id, Vec<Id>>, id: Id) -> Id {
    let all = records.get(&id).into_iter().flatten();
    all.min().copied().unwrap_or(id)
}

/// What chance goes by. Outfits of ours that nobody got have other numbers at the next run, so
/// these go by their pieces.
fn chance_id(game: &Game, thing: Id) -> String {
    match game.outfit(thing).filter(|_| combine::is_ours(game, thing)) {
        Some(ours) => ours.items.iter().map(|id| game.text_id(*id)).collect(),
        None => game.text_id(thing),
    }
}

/// How many NPCs a line names.
const NAMES: usize = 100;
const NO_OUTFIT: &str = "has no outfit, and SPID gives one only in place of another";
const FEW: &str =
    "only single pieces such as gloves are there for them, and only some people get those";

/// What a rule gives to an NPC.
#[derive(Clone, Copy)]
struct Chosen {
    rule: usize,
    thing: Id,
    /// It wins over other mods.
    first: bool,
    /// It is what the NPC wears anyway. Some versions of SPID left people naked then.
    already: bool,
}

struct Somebody<'a> {
    npc: &'a Npc,
    person: Person<'a>,
    /// The game picks another NPC for this one each time.
    placeholder: bool,
    /// The numbers of the rules that fit.
    rules: Vec<usize>,
    /// What other mods give, and where that stands. Only looked up for those with a rule.
    given: Vec<Given<'a>>,
}

/// One that the game can pick for a placeholder, and the rules that fit this one then.
struct Pick {
    id: Id,
    rules: Vec<usize>,
}

/// What another mod gives to an NPC, or may give.
#[derive(Clone, Copy)]
pub struct Given<'a> {
    pub what: What,
    pub thing: Id,
    pub fits: Fits,
    /// Of 100, if only the dice of SPID decide.
    pub chance: Option<f32>,
    pub place: &'a str,
}

/// If all outfits that other mods give are empty. SPID takes the clothes of such people away.
pub fn is_stripped(game: &Game, given: &[Given]) -> bool {
    let mut outfits = given
        .iter()
        .filter(|given| given.what == What::Outfit)
        .peekable();
    let is_empty = |id| {
        game.outfit(id)
            .is_some_and(|outfit| outfit.items.is_empty())
    };
    outfits.peek().is_some() && outfits.all(|given| is_empty(given.thing))
}

/// What our rules have given to an NPC.
#[derive(Default)]
struct Worn {
    outfit: Option<Id>,
    /// What some of those have instead who are made from this NPC.
    or: Vec<Id>,
    /// No rule of others can win over this outfit.
    first: bool,
    pieces: Vec<Id>,
}

/// The things of a rule that people of these races and this sex can wear. A mod can bring hundreds
/// of outfits, and thousands of people are alike in this.
type Suited = HashMap<(usize, Vec<Id>, Fits), Vec<(Fit, Id)>>;

/// Who has an outfit as a uniform, and in which army. The same for what is on the body then, because
/// a mod often has one armour as an outfit and as a piece.
type Uniforms = HashMap<Id, BTreeSet<(Option<Id>, String)>>;

/// What is the same for everybody who can have one of these things.
struct Entry<'a> {
    /// What chance goes by.
    id: String,
    /// The mod, if the rule names all of it and not only this one.
    home: Option<&'a str>,
    /// It is not from the game itself.
    of_mod: bool,
}

/// What the choice for one person already found out for the next ones.
#[derive(Default)]
struct Shared<'a> {
    suited: Suited,
    uniforms: Uniforms,
    entries: HashMap<(usize, Id), Entry<'a>>,
    /// Why there is nothing for those who are alike.
    whys: HashMap<(usize, Vec<Id>, Fits), &'static str>,
}

struct Planner<'a> {
    game: &'a Game,
    adults: Adults<'a>,
    rules: &'a [Found<'a>],
    never: HashSet<Id>,
    followers: bool,
    /// Of those who have several.
    records: HashMap<Id, Vec<Id>>,
    groups: Groups,
    made: &'a Made,
    picks: HashMap<Id, Vec<Pick>>,
    /// The placeholders come last, because they are only named if the others are not enough.
    npcs: Vec<Somebody<'a>>,
    users: Users,
    worn: HashMap<Id, Worn>,
    /// The outfits of ours that somebody gets.
    used: BTreeSet<Id>,
    dice: bool,
    shares: &'a [spid::Share],
    /// Who gets something on top, by the rules for that.
    on_top: HashMap<usize, HashSet<Id>>,
    kept: &'a HashMap<Id, &'static str>,
    plan: Plan,
}

pub fn plan(
    game: &Game,
    rules: &Rules,
    kinds: &Kinds,
    others: &Others,
    made: &Made,
    problems: Vec<String>,
) -> Plan {
    let mut plan = Plan {
        problems,
        bare: kinds
            .covering
            .as_ref()
            .map_or(Vec::new(), |all| all.bare.clone()),
        left_out: game.left_out().count(),
        general: rules.shares.clone(),
        ..Plan::default()
    };
    if made.left_out > 0 {
        plan.problems.push(format!(
            "There is no room for {} of the outfits made of single pieces. One plugin can have 2048, \
             with pieces from 250 mods. Choose fewer mods for some groups.",
            made.left_out
        ));
    }
    for plugin in &game.plugins {
        let name = &plugin.name;
        if plugin.broken {
            plan.problems.push(format!(
                "{name} is damaged. Install its mod again. Until then nobody from it, and from the \
                 plugins that it changes, gets anything."
            ));
        }
        for missing in &plugin.missing {
            plan.problems
                .push(format!("{name} needs {missing}, which is not active."));
        }
    }
    let adults: Adults = game.adults().map(|npc| (npc.id, npc)).collect();
    let found = rules.rules.iter();
    let found = found.map(|rule| find(game, &adults, rule, kinds, &mut plan.problems));
    let found: Vec<_> = found.collect();
    let fitting = |person: &Person, id: Id| -> Vec<usize> {
        let rules = found.iter().zip(0..);
        let rules = rules.filter(|(rule, _)| rule.fits(game, person, id));
        rules.map(|(_, number)| number).collect()
    };
    // This is most of the work, so each part of the processor does some of it.
    let all: Vec<_> = adults.values().copied().collect();
    let looked_at = in_parallel(&all, |npc| {
        let person = Person::new(game, &adults, npc, None);
        let placeholder = is_placeholder(game, npc);
        let picks = game.picks(npc).into_iter().map(|pick| Pick {
            id: pick.id,
            rules: match placeholder {
                true => fitting(&Person::new(game, &adults, npc, Some(pick)), pick.id),
                false => Vec::new(),
            },
        });
        let picks: Vec<_> = picks.collect();
        let somebody = is_somebody(game, &person).then(|| {
            let rules = fitting(&person, npc.id);
            let given = match rules.is_empty() {
                true => Vec::new(),
                false => given(game, others, &adults, npc),
            };
            Somebody {
                npc,
                person,
                placeholder,
                rules,
                given,
            }
        });
        (npc.id, picks, somebody)
    });
    let (mut picks, mut npcs) = (HashMap::new(), Vec::new());
    for (id, those, somebody) in looked_at {
        picks.insert(id, those);
        npcs.extend(somebody);
    }
    npcs.sort_by_key(|npc| (npc.placeholder, npc.npc.id));
    plan.problems.extend(missing(game, &found, &npcs));
    let general = plan.general.as_ref();
    plan.problems
        .extend(without_effect(&found, &npcs, kinds, general));

    let never = rules.people.never.iter();
    let never = never.filter_map(|name| game.find(name));
    let mut planner = Planner {
        game,
        adults,
        rules: &found,
        never: never.collect(),
        followers: rules.people.followers,
        records: several_records(game, npcs.iter().map(|npc| npc.npc)),
        groups: Groups::new(game),
        made,
        picks,
        npcs,
        users: game.users(),
        worn: HashMap::new(),
        used: BTreeSet::new(),
        dice: others.dice,
        shares: &others.shares,
        on_top: HashMap::new(),
        kept: &rules.kept,
        plan,
    };
    let with = |what| -> Vec<usize> {
        let rules = planner.rules.iter().zip(0..);
        let rules = rules.filter(|(rule, _)| rule.gives(what));
        rules.map(|(_, number)| number).collect()
    };
    let (outfits, sleep, pieces) = (with(What::Outfit), with(What::Sleep), with(What::Piece));
    planner.give(What::Outfit, &outfits);
    planner.give(What::Sleep, &sleep);
    for rule in pieces {
        planner.choose_some(rule);
        planner.give(What::Piece, &[rule]);
    }
    planner.keep_gear(&outfits);
    planner.count(kinds, &rules.crowd);
    let keep = planner.plan.not.iter();
    let keep = keep.filter(|one| one.what == What::Outfit && one.why == suits::NOTHING);
    let keep = keep.filter_map(|one| game.find(&one.npc.named.id));
    let keep: BTreeSet<_> = keep.map(|id| first_record(&planner.records, id)).collect();
    let used: BTreeSet<_> = planner.used;
    let mut plan = planner.plan;
    if !keep.is_empty() {
        plan.problems.push(format!(
            "Some people keep their clothes, because nothing in your mods suits them. People with \
             that: {}.",
            keep.len()
        ));
    }
    if !used.is_empty() {
        let (bytes, needs) = game.plugin_with(&used);
        plan.plugin = Some(Ours {
            name: combine::PLUGIN,
            outfits: used.len(),
            needs: needs.into_iter().map(str::to_string).collect(),
            bytes,
        });
    }
    plan
}

/// Says which rules nobody fits, and which never have a turn because of the ones before them.
fn without_effect(
    rules: &[Found],
    npcs: &[Somebody],
    kinds: &Kinds,
    general: Option<&Shares>,
) -> Vec<String> {
    let mut problems = Vec::new();
    // By the kinds that no mod has for them, with those who have some.
    let mut keep: BTreeMap<&[Kind], (BTreeSet<Id>, BTreeSet<&str>)> = BTreeMap::new();
    for (rule, number) in rules.iter().zip(0..) {
        let mut problem = |text| problems.push(format!("Rule \"{}\": {text}", rule.rule.name));
        let fitting = npcs.iter().filter(|npc| npc.rules.contains(&number));
        let fitting: Vec<_> = fitting.collect();
        if rule.rule.by_kind {
            // The reason for this is told already, and special clothes are only an addition.
            if rule.rule.mods.is_empty() || rule.rule.auto.owner.is_some() {
                continue;
            }
            let gets = |npc: &&&Somebody| npc.rules.iter().any(|n| rules[*n].gives_outfits());
            let keeping = fitting.iter().filter(|npc| !gets(npc));
            let keeping = keeping.map(|npc| npc.npc.id);
            let (people, others) = keep.entry(&rule.rule.kinds).or_default();
            people.extend(keeping);
            let stock = rule.rule.mods.iter().filter_map(|name| kinds.stock(name));
            let things = stock.flat_map(|stock| stock.outfits.iter().chain(&stock.bodies));
            let tags = things.filter_map(|id| kinds.tag(*id));
            let is_one = |own: Kind| rule.rule.kinds.iter().any(|kind| kind.takes(own));
            others.extend(
                tags.filter(|tag| tag.kind.is_ok_and(is_one))
                    .filter_map(|tag| match tag.owner? {
                        For::Some(at) => Some(OWNERS[at].name),
                        _ => None,
                    }),
            );
            continue;
        }
        if fitting.is_empty() && rule.rule.auto.top.is_none() {
            problem("Nobody fits it, so it does nothing.".into());
            continue;
        }
        for (what, name) in [
            (What::Outfit, "outfit"),
            (What::Sleep, "outfit for the night"),
        ] {
            let gives = |rule: &&usize| rules[**rule].gives(what);
            let first = fitting
                .iter()
                .filter_map(|npc| npc.rules.iter().find(gives));
            let first: BTreeSet<_> = first.collect();
            if gives(&&number) && !first.contains(&number) {
                let names = first.iter().map(|rule| &*rules[**rule].rule.name);
                let names = names.collect::<Vec<_>>().join(", ");
                problem(format!(
                    "Nobody gets an {name} from it, because these rules come first: {names}."
                ));
            }
        }
    }
    // General counts these people already.
    let is_told = |kind: &Kind| {
        general.is_some_and(|both| {
            [&both.women, &both.men]
                .iter()
                .any(|one| one.lacks.contains_key(kind))
        })
    };
    for (kinds, (people, others)) in keep {
        if people.is_empty() || kinds.iter().any(is_told) {
            continue;
        }
        let kinds: Vec<_> = kinds.iter().map(|kind| kind.text()).collect();
        let kinds = kinds.join(" or ");
        let why = match &*others.into_iter().collect::<Vec<_>>() {
            [] => format!("no {kinds}"),
            [one] => format!("{kinds} only for {one}"),
            [one, other] => format!("{kinds} only for {one} and {other}"),
            [one, other, ..] => format!("{kinds} only for {one}, {other} and others"),
        };
        problems.push(format!(
            "The mods have {why}. People who keep their clothes because of that: {}.",
            people.len()
        ));
    }
    problems
}

/// Real mods have hundreds of lines that may win, so only the first of each file is named.
fn by_file(places: &[String]) -> Vec<String> {
    let file = |place: &String| {
        place
            .rsplit_once(", line ")
            .map(|(file, _)| file.to_string())
    };
    let files = places.chunk_by(|a, b| file(a) == file(b));
    let name = |places: &[String]| match places {
        [one] => one.clone(),
        _ => format!("{} and {} more", places[0], places.len() - 1),
    };
    files.map(name).collect()
}

/// Does the same for all of them, in the same order.
pub fn in_parallel<T: Sync, R: Send>(all: &[T], work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let threads = thread::available_parallelism().map_or(1, usize::from);
    let work = &work;
    thread::scope(|scope| {
        let parts = all.chunks(all.len().div_ceil(threads).max(1));
        let parts =
            parts.map(|part| scope.spawn(move || part.iter().map(work).collect::<Vec<_>>()));
        let parts: Vec<_> = parts.collect();
        let done = parts.into_iter().map(|part| part.join().unwrap());
        done.flatten().collect()
    })
}

/// The first of these rules that is one of the fitting ones.
fn first(rules: &[usize], fitting: &[usize]) -> Option<usize> {
    rules.iter().copied().find(|rule| fitting.contains(rule))
}

/// If all of these races can wear it.
fn can_wear(game: &Game, races: &[&Race], thing: Id) -> Fits {
    let fits = |armor: &Armor| each(races, |race| game.can_wear(race, armor));
    match (game.outfit(thing), game.armor(thing)) {
        (Some(outfit), _) => {
            let armors = outfit.items.iter().filter_map(|id| game.armor(*id));
            all(armors.map(fits))
        }
        (_, Some(armor)) => fits(armor),
        _ => Some(true),
    }
}

/// If a piece is only made for women. A man would be invisible there, or wear something of the game
/// instead. Of an outfit only what hides skin counts, because the rest is just not there, and boots
/// of the game go well with clothes that are made for him.
fn has_a_hole(game: &Game, race: &Race, thing: Id) -> bool {
    // Head, hair, body, hands and feet.
    const SKIN: u32 = 0x8F;
    let Some(outfit) = game.outfit(thing) else {
        let armor = game.armor(thing);
        return armor.is_some_and(|armor| game.only_for_women(race, armor));
    };
    let mut armors = outfit.items.iter().filter_map(|id| game.armor(*id));
    armors.any(|armor| match armor.slots & BODY {
        0 => armor.slots & SKIN != 0 && game.leaves_a_hole(race, armor),
        _ => game.only_for_women(race, armor),
    })
}

/// If people of this race and sex can put it on.
pub fn wearable(game: &Game, (race, female): (&Race, bool), thing: Id) -> bool {
    can_wear(game, &[race], thing) == Some(true)
        && (female || !has_a_hole(game, race, thing))
        && lacks(game, race, female, thing).next().is_none()
}

/// If this can be given to people of this race and sex.
pub fn suits(game: &Game, rule: &Found, (race, female): (&Race, bool), thing: Id) -> bool {
    wearable(game, (race, female), thing)
        && rule.fit(game, [(race, female)].into_iter(), thing) != Fit::Bare
}

/// The same for all that this person may be.
fn suits_person(game: &Game, rule: &Found, person: &Person, thing: Id) -> bool {
    let mut looks = looks(game, person).peekable();
    looks.peek().is_some() && looks.all(|look| suits(game, rule, look, thing))
}

/// If a mesh of this thing is not there, for one of the races and sexes that this may be.
fn lacks_mesh(game: &Game, person: &Person, thing: Id) -> bool {
    looks(game, person).any(|(race, sex)| lacks(game, race, sex, thing).next().is_some())
}

/// The pieces of this thing whose mesh is not there.
fn lacks<'a>(
    game: &'a Game,
    race: &'a Race,
    female: bool,
    thing: Id,
) -> impl Iterator<Item = &'a Armor> {
    pieces_of(game, thing).filter(move |armor| game.lacks_mesh(race, armor, female))
}

/// All that the game may take for this thing.
fn pieces_of(game: &Game, thing: Id) -> impl Iterator<Item = &Armor> {
    let outfit = game.outfit(thing).into_iter();
    outfit
        .flat_map(|outfit| armors(game, outfit))
        .chain(game.armor(thing))
}

/// The worst of its pieces, on any of these.
fn fit<'a>(
    meshes: &Meshes,
    game: &Game,
    wearers: impl Iterator<Item = (&'a Race, bool)>,
    thing: Id,
) -> Fit {
    let fits = wearers.flat_map(|(race, female)| {
        pieces_of(game, thing).map(move |armor| meshes.of(game, race, female, armor))
    });
    fits.max().unwrap_or_default()
}

/// The races and sexes that this person may have.
pub fn looks<'a>(game: &'a Game, person: &Person<'a>) -> impl Iterator<Item = (&'a Race, bool)> {
    let female = person.is_female();
    let sexes = [false, true].into_iter();
    let sexes = sexes.filter(move |sex| female.is_none_or(|female| female == *sex));
    let races = person.races(game);
    sexes.flat_map(move |sex| races.clone().into_iter().map(move |race| (race, sex)))
}

/// The NPCs that the game may take the outfit from, as SkyPatcher has changed it.
pub fn sources<'a>(game: &'a Game, adults: &Adults<'a>, person: &Person<'a>) -> Vec<Person<'a>> {
    let sources = person.inventory.iter();
    let sources = sources.filter(|_| is_placeholder(game, person.npc));
    sources
        .map(|npc| Person::new(game, adults, npc, None))
        .collect()
}

/// What other mods give to an NPC before it can have something from us.
pub fn given<'a>(game: &Game, others: &'a Others, adults: &Adults, npc: &Npc) -> Vec<Given<'a>> {
    let mut person = Person::new(game, adults, npc, None);
    let sources = sources(game, adults, &person);
    let mut given = by_skypatcher(game, others, &person, &sources);
    // SPID would win over SkyPatcher. So if it is not sure, the NPC stays as it is.
    for given in &mut given {
        given.fits = Some(true);
    }
    given.extend(by_spid(game, others, &mut person));
    given
}

/// What SkyPatcher gives to this person, or may give, in its order.
pub fn by_skypatcher<'a>(
    game: &Game,
    others: &'a Others,
    person: &Person,
    sources: &[Person],
) -> Vec<Given<'a>> {
    let given = others.skypatcher.iter().flat_map(|line| {
        let picked = sources.iter().map(|person| line.fits(game, person));
        // Only if the game picks this one.
        let picked = picked.map(|fits| fits.filter(|fits| !fits));
        let fits = any(picked.chain([line.fits(game, person)]));
        let gives = line.gives.iter();
        gives.map(move |(what, thing)| Given {
            what: *what,
            thing: *thing,
            fits,
            chance: None,
            place: &line.place,
        })
    });
    given.filter(|given| given.fits != Some(false)).collect()
}

/// What SPID gives to this person, or may give, in its order.
pub fn by_spid<'a>(game: &Game, others: &'a Others, person: &mut Person) -> Vec<Given<'a>> {
    spid::give_keywords(&others.spid, game, person);
    let mut wears = HashMap::new();
    let given = others.spid.iter().filter_map(|line| {
        let (what, thing) = line.gives?;
        let (fits, chance) = line.fits(game, person);
        if fits == Some(false) {
            return None;
        }
        let wears = wears.entry(thing);
        let wears = *wears.or_insert_with(|| can_wear(game, &person.races(game), thing));
        Some(Given {
            what,
            thing,
            fits: all([fits, wears]),
            chance: chance.filter(|_| wears == Some(true)),
            place: &line.place,
        })
    });
    given.filter(|given| given.fits != Some(false)).collect()
}

impl<'a> Planner<'a> {
    /// Those that the game can pick for this NPC.
    fn picks(&self, npc: Id) -> &[Pick] {
        self.picks.get(&npc).map_or(&[], Vec::as_slice)
    }

    /// Why no rule is about this one, by what the user has decided about people.
    fn keeps(&self, npc: Id, follows: Fits) -> Option<&'static str> {
        if self.never.contains(&npc) {
            return Some("you chose that this person never changes");
        }
        // Whoever only may be able to counts too.
        let follows = follows != Some(false) && !self.followers;
        follows.then_some("can follow you, and keeps the gear that you give")
    }

    /// Counts which types people have on now, each person once.
    fn count(&mut self, kinds: &Kinds, crowd: &HashMap<Id, (bool, Id)>) {
        let Some(shares) = &mut self.plan.general else {
            return;
        };
        let mut met = HashSet::new();
        for somebody in &self.npcs {
            let Some((female, whose)) = crowd.get(&somebody.npc.id) else {
                continue;
            };
            let worn = self.worn.get(&somebody.npc.id).and_then(|worn| worn.outfit);
            let Some(outfit) = worn.or_else(|| somebody.person.outfit()) else {
                continue;
            };
            // One that is made of pieces is what its largest one is.
            let of_body = || {
                let mut items = items(self.game, outfit).into_iter();
                items.find_map(|item| kinds.kind(self.game.find(&item.named.id)?))
            };
            let kind = kinds.kind(outfit).or_else(of_body);
            let kind = kind.filter(|kind| kind.is_for_body());
            let kind = kind.or_else(|| kinds.worn(outfit).map(Kind::of));
            if let Some(kind) = kind.filter(|_| met.insert(*whose)) {
                *shares.of(*female).wear.entry(kind).or_default() += 1;
            }
        }
    }

    /// If a rule wins over what other mods give. The outfit that somebody chose for one person does.
    fn wins(&self, number: usize, somebody: &Somebody, what: What) -> bool {
        let rule = self.rules[number].rule;
        let given = || somebody.given.iter().any(|given| given.what == what);
        let is_needed = || rule.is_choice() && given() || is_stripped(self.game, &somebody.given);
        rule.over_others || what == What::Outfit && is_needed()
    }

    /// Who gets something on top of their clothes, if a rule is only for some of them. Whoever has
    /// something of the type already counts too.
    fn choose_some(&mut self, number: usize) {
        let (game, found) = (self.game, &self.rules[number]);
        let auto = &found.rule.auto;
        let (Some(top), Some((female, kind))) = (auto.top, auto.share) else {
            return;
        };
        let is_one = |somebody: &&Somebody| {
            let person = &somebody.person;
            let keeps = self.keeps(person.npc.id, person.can_follow());
            somebody.rules.contains(&number) && !somebody.placeholder && keeps.is_none()
        };
        let all: Vec<_> = self.npcs.iter().filter(is_one).collect();
        let has_one = |somebody: &&Somebody| {
            let worn = self.worn.get(&somebody.npc.id);
            let outfit = worn.and_then(|worn| worn.outfit);
            let outfit = outfit.or(somebody.person.outfit());
            let mut pieces = outfit.into_iter().flat_map(|id| pieces_of(game, id));
            pieces.any(|armor| {
                found
                    .kinds
                    .kind(armor.id)
                    .is_some_and(|own| kind.takes(own))
            })
        };
        let whose = |somebody: &Somebody| first_record(&self.records, somebody.npc.id);
        let people: HashSet<_> = all.iter().map(|one| whose(one)).collect();
        let wanted = (people.len() * usize::from(top) + 50) / 100;
        let (with, mut without): (Vec<_>, Vec<_>) = all.into_iter().partition(has_one);
        let with: HashSet<_> = with.into_iter().map(whose).collect();
        // Whoever has one in the city gets one for the battle too.
        without.sort_by_cached_key(|somebody| {
            let id = whose(somebody);
            let chance = by_chance(&game.text_id(id), &kind.to_string());
            (!with.contains(&id), chance, id)
        });
        let mut shared = Shared::default();
        let gets = without.into_iter().filter(|somebody| {
            let (mut unless, mut odds) = (Vec::new(), 1.0);
            let choice = self.choose(
                What::Piece,
                number,
                somebody,
                &mut shared,
                &mut unless,
                &mut odds,
            );
            choice.is_ok()
        });
        let (mut people, mut some) = (with.clone(), HashSet::new());
        let mut again = HashSet::new();
        for somebody in gets {
            let id = whose(somebody);
            if with.contains(&id) {
                again.insert(id);
            } else if people.insert(id) && people.len() > wanted {
                break;
            }
            some.insert(somebody.npc.id);
        }
        self.on_top.insert(number, some);
        if let Some(shares) = &mut self.plan.general {
            // The others are counted when they get it.
            let count = with.len() - again.len();
            shares.of(female).types.insert(kind, count);
        }
    }

    /// Gives each NPC something from the first of these rules that fits.
    fn give(&mut self, what: What, rules: &[usize]) {
        let game = self.game;
        let mut chosen: BTreeMap<Id, Chosen> = BTreeMap::new();
        let (mut dressed, mut not) = (Vec::new(), Vec::new());
        let mut counted: BTreeMap<usize, (usize, usize)> = BTreeMap::new();
        let mut other_body: BTreeMap<usize, Vec<Id>> = BTreeMap::new();
        let mut as_picked: BTreeMap<String, usize> = BTreeMap::new();
        let mut shared = Shared::default();
        for somebody in &self.npcs {
            let npc = somebody.npc;
            let person = &somebody.person;
            let id = game.text_id(npc.id);
            let records = self.records.get(&npc.id).into_iter().flatten();
            let others = records.filter(|id| **id != npc.id);
            let known = Known {
                named: title(id, person.name(), &npc.editor_id),
                other_records: others.map(|id| game.text_id(*id)).collect(),
                woman: person.is_female(),
                group: self.groups.first(person),
                town: self.groups.town(person),
            };
            // Then the lines for these do it all.
            let has_rule = |pick: &Pick| {
                let rule = chosen.get(&pick.id).map(|choice| choice.rule);
                rule == first(rules, &pick.rules)
            };
            let picks = self.picks(npc.id).iter();
            let is_done = somebody.placeholder && picks.clone().all(has_rule);
            let is_one = |number: &usize| {
                let some = self.on_top.get(number);
                some.is_none_or(|some| some.contains(&npc.id))
            };
            let number = first(rules, &somebody.rules).filter(is_one);
            let Some(number) = number.filter(|_| !is_done) else {
                let mut picks = picks.filter(|_| somebody.placeholder);
                if what != What::Outfit {
                } else if picks.any(|pick| chosen.contains_key(&pick.id)) {
                    for name in known.group.into_iter().chain(known.town) {
                        *as_picked.entry(name.into()).or_default() += 1;
                    }
                } else if let Some(rule) = self.rules.iter().find(|rule| rule.spares(game, person))
                {
                    let usual = match person.outfit() {
                        Some(_) => "has special clothes that nobody else wears",
                        None => NO_OUTFIT,
                    };
                    let why = self.keeps(npc.id, Some(false)).unwrap_or(usual);
                    not.push(NotDressed {
                        npc: known,
                        rule: rule.rule.name.clone(),
                        what,
                        why: why.into(),
                    });
                } else if self.plan.general.is_some() && !somebody.placeholder {
                    let own = || self.kept.get(&npc.id).copied();
                    let why = self.keeps(npc.id, person.can_follow()).or_else(own);
                    not.extend(why.map(|why| NotDressed {
                        npc: known,
                        rule: general::NAME.into(),
                        what,
                        why: why.into(),
                    }));
                }
                continue;
            };
            let rule = self.rules[number].rule.name.clone();
            let (mut unless, mut odds) = (Vec::new(), 1.0);
            match self.choose(what, number, somebody, &mut shared, &mut unless, &mut odds) {
                Ok((thing, more)) => {
                    let first = self.wins(number, somebody, what);
                    let choice = Chosen {
                        rule: number,
                        thing,
                        first,
                        already: what == What::Outfit
                            && !first
                            && person.wears(thing) == Some(true),
                    };
                    let (all, rarely) = counted.entry(number).or_insert((0, 0));
                    *all += 1;
                    *rarely += usize::from(odds < 0.5);
                    let meshes = &self.rules[number].kinds.meshes;
                    if fit(meshes, game, looks(game, person), thing) == Fit::OtherBody {
                        other_body.entry(number).or_default().push(thing);
                    }
                    chosen.insert(npc.id, choice);
                    let now = person.outfit().filter(|_| what == What::Outfit);
                    let npc = Dressed {
                        npc: known,
                        editor_id: npc.editor_id.clone(),
                        rule,
                        what,
                        now: now.map(|now| named(game, now)),
                        gets: got(game, thing),
                        or: Vec::new(),
                        keeps: Vec::new(),
                        unless: by_file(&unless),
                        more,
                        chance: (odds < 1.0).then_some((odds * 100.0).round() as u8),
                    };
                    dressed.push(npc);
                }
                Err(why) => not.push(NotDressed {
                    npc: known,
                    rule,
                    what,
                    why,
                }),
            }
        }
        self.plan.as_picked.extend(as_picked);
        for (number, (all, rarely)) in counted {
            if rarely > 0 {
                let when = if what == What::Sleep {
                    "for the night "
                } else {
                    ""
                };
                self.plan.problems.push(format!(
                    "Rule \"{}\": Another mod also gives clothes {when}by chance, and those win most of \
                     the time. People with that: {rarely} of {all}.",
                    self.rules[number].rule.name
                ));
            }
        }
        for (number, things) in other_body {
            self.plan.problems.push(format!(
                "Rule \"{}\": Some of the clothes are made for another body than yours, such as {}. They \
                 may not fit. People who get them: {}.",
                self.rules[number].rule.name,
                named(game, things[0]).name,
                things.len()
            ));
        }
        let mut failed = self.write(what, rules, &chosen);
        let mut or = HashMap::new();
        if what == What::Outfit && self.dice {
            chosen.retain(|id, _| !failed.contains_key(&game.text_id(*id)));
            self.spread(rules, &chosen);
            or = chosen
                .keys()
                .map(|id| (game.text_id(*id), &*self.worn[id].or))
                .collect();
        }
        let mut people = HashSet::new();
        for (id, choice) in &chosen {
            let share = self.rules[choice.rule].rule.auto.share;
            let share = share.filter(|_| {
                !failed.contains_key(&game.text_id(*id))
                    && people.insert(first_record(&self.records, *id))
            });
            if let (Some((female, kind)), Some(shares)) = (share, &mut self.plan.general) {
                let share = shares.of(female);
                match kind == Kind::default() {
                    true => share.others += 1,
                    false => *share.types.entry(kind).or_default() += 1,
                }
            }
        }
        for mut npc in dressed {
            let or = or.get(&npc.npc.named.id).into_iter().copied().flatten();
            npc.or = or.map(|thing| got(game, *thing)).collect();
            match failed.remove(&npc.npc.named.id) {
                None => {
                    for got in npc.or.iter().chain([&npc.gets]) {
                        let id = &got.named.id;
                        if !self.plan.looks.contains_key(id)
                            && let Some(thing) = game.find(id)
                        {
                            self.plan.looks.insert(id.clone(), items(game, thing));
                        }
                    }
                    self.plan.npcs.push(npc);
                }
                Some(why) => not.push(NotDressed {
                    npc: npc.npc,
                    rule: npc.rule,
                    what,
                    why,
                }),
            }
        }
        self.plan.not.extend(not);
    }

    /// New clothes take the place of the whole outfit, and those of guards have a shield in it. So
    /// whoever fights with something from the old one gets it back, if its place is still free.
    fn keep_gear(&mut self, rules: &[usize]) {
        let game = self.game;
        let is_gear = |id: &Id| {
            let shield = game.armor(*id).map(|armor| armor.slots & SHIELD != 0);
            shield.unwrap_or_else(|| game.weapon(*id).is_some())
        };
        let mut keeps: BTreeMap<Id, (usize, Vec<Id>)> = BTreeMap::new();
        for somebody in &self.npcs {
            let person = &somebody.person;
            let worn = self.worn.get(&person.npc.id);
            let Some((worn, new)) = worn.and_then(|worn| Some((worn, worn.outfit?))) else {
                continue;
            };
            let own = person.outfit();
            let own = own.filter(|own| person.wears(*own) == Some(true));
            let own = own.and_then(|own| game.outfit(own)).into_iter();
            let own = own.flat_map(|own| own.items.iter().flat_map(|id| game.parts(*id)));
            let carries: Vec<_> = person.carries().map(|(thing, _)| thing).collect();
            let has = || {
                let clothes = std::iter::once(&new).chain(&worn.or);
                clothes.chain(&worn.pieces).chain(&carries)
            };
            let mut gear: Vec<Id> = Vec::new();
            for id in own {
                let things = game.things(id);
                let is_free = |id: &Id| {
                    let mut has = has().chain(&gear);
                    has.all(|thing| overlaps(game, *thing, *id) == Some(false))
                };
                if each(&things, is_gear) == Some(true) && things.iter().all(is_free) {
                    gear.push(id);
                }
            }
            if let Some(rule) = first(rules, &somebody.rules).filter(|_| !gear.is_empty()) {
                keeps.insert(person.npc.id, (rule, gear));
            }
        }
        let most = keeps.values().map(|(_, gear)| gear.len()).max();
        for at in 0..most.unwrap_or(0) {
            let one = |(id, (rule, gear)): (&Id, &(usize, Vec<Id>))| {
                let choice = Chosen {
                    rule: *rule,
                    thing: *gear.get(at)?,
                    first: self.worn[id].first,
                    already: false,
                };
                Some((*id, choice))
            };
            let chosen: BTreeMap<_, _> = keeps.iter().filter_map(one).collect();
            let failed = self.write(What::Piece, rules, &chosen);
            for npc in &mut self.plan.npcs {
                let id = &npc.npc.named.id;
                let choice = game.find(id).and_then(|id| chosen.get(&id));
                if npc.what == What::Outfit && !failed.contains_key(id) {
                    // Of a list the first one, as in the pictures.
                    let gear = choice.map(|choice| game.things(choice.thing)[0]);
                    npc.keeps.extend(gear.map(|gear| named(game, gear)));
                }
            }
        }
    }

    /// The lines for SPID. It also reaches those who are made from an NPC, so who should not get
    /// this is excluded by name. Returns who has no line, and why.
    fn write(
        &mut self,
        what: What,
        rules: &[usize],
        chosen: &BTreeMap<Id, Chosen>,
    ) -> HashMap<String, String> {
        let game = self.game;
        let mut lines: BTreeMap<(bool, Id, Vec<Id>), Vec<Id>> = BTreeMap::new();
        let mut failed = HashMap::new();
        for (id, choice) in chosen {
            if choice.already {
                failed.insert(game.text_id(*id), "wears it already".into());
                continue;
            }
            let not = self.others_of(what, rules, *id, choice, chosen);
            if let Some(name) = self.unreadable(&not, *id, choice.thing) {
                failed.insert(
                    game.text_id(*id),
                    format!("SPID cannot read the name {name}"),
                );
                continue;
            }
            let line = lines.entry((choice.first, choice.thing, not)).or_default();
            line.push(*id);
            let worn = self.worn.entry(*id).or_default();
            match what {
                What::Outfit => (worn.outfit, worn.first) = (Some(choice.thing), choice.first),
                What::Sleep => (),
                What::Piece => worn.pieces.push(choice.thing),
            }
        }
        for ((first, thing, not), npcs) in &lines {
            let text = if *first {
                &mut self.plan.first
            } else {
                &mut self.plan.last
            };
            let arrows = arrows(game, *thing).map(|arrows| (arrows, "|20"));
            for npcs in npcs.chunks(NAMES) {
                if combine::is_ours(game, *thing) {
                    self.used.insert(*thing);
                }
                for (thing, rest) in [(*thing, "")].into_iter().chain(arrows) {
                    *text += &spid::write(game, what, thing, npcs, not, self.followers, rest);
                }
            }
        }
        failed
    }

    /// Who is made from this one, so that SPID would reach them too, and must not get this.
    fn others_of(
        &self,
        what: What,
        rules: &[usize],
        id: Id,
        choice: &Chosen,
        chosen: &BTreeMap<Id, Chosen>,
    ) -> Vec<Id> {
        let game = self.game;
        // Of outfits the first one counts, but pieces add up. So nobody with a line of their own is
        // reached by that of another.
        let same_thing = |id: Id| {
            let same = |own: &Chosen| own.thing == choice.thing && !own.already;
            what != What::Piece && chosen.get(&id).is_some_and(same)
        };
        let wanted = |user: Id| {
            let Some(npc) = self.adults.get(&user) else {
                return false;
            };
            let picks = self.picks(user);
            let pick = picks.iter().find(|pick| pick.id == id);
            let picked = pick.and_then(|pick| self.adults.get(&pick.id).copied());
            let those = game.sources_with(npc, Part::Factions, picked);
            if self.keeps(user, can_follow(&those)).is_some() {
                return false;
            }
            if npc.template == Some(id) {
                return same_thing(user);
            }
            match pick {
                // Too far away for SPID to see.
                None => true,
                Some(_) if what == What::Piece && chosen.contains_key(&user) => false,
                // A placeholder. It may have got something itself from a rule before this one.
                Some(pick) if npc.takes(Part::Inventory) => {
                    let own = self.worn.get(&user).into_iter();
                    let mut own = own.flat_map(|own| {
                        let outfits = own.outfit.iter().chain(&own.or);
                        outfits.chain(&own.pieces)
                    });
                    first(rules, &pick.rules) == Some(choice.rule)
                        && !(what == What::Piece
                            && own.any(|id| overlaps(game, *id, choice.thing) != Some(false)))
                }
                Some(_) => same_thing(user),
            }
        };
        let users = self.users.of(id);
        let mut not: Vec<_> = users.filter(|user| !wanted(*user)).collect();
        // Then the game made this one of somebody who never changes.
        let picks = self.picks(id).iter().map(|pick| pick.id);
        not.extend(picks.filter(|pick| self.never.contains(pick)));
        not.sort();
        not.dedup();
        not
    }

    /// The first name of a plugin in such a line that SPID cannot read.
    fn unreadable(&self, not: &[Id], id: Id, thing: Id) -> Option<&str> {
        let homes = not.iter().chain([&id, &thing]);
        let mut names = homes.filter_map(|id| Some(&*self.game.home(*id)?.name));
        names.find(|name| !spid::can_name(name))
    }

    /// What the person gets from this rule, or why it gets nothing.
    fn choose(
        &self,
        what: What,
        number: usize,
        somebody: &Somebody<'a>,
        shared: &mut Shared<'a>,
        unless: &mut Vec<String>,
        odds: &mut f32,
    ) -> Result<(Id, bool), String> {
        let (game, rule) = (self.game, &self.rules[number]);
        let person = &somebody.person;
        if let Some(why) = self.keeps(person.npc.id, person.can_follow()) {
            return Err(why.into());
        }
        if what == What::Outfit && person.outfit().is_none() {
            return Err(NO_OUTFIT.into());
        }
        let given = |what| {
            let given = somebody.given.iter();
            given.filter(move |given| given.what == what)
        };

        if what != What::Piece && !self.wins(number, somebody, what) {
            for given in given(what) {
                if given.fits.is_some() {
                    return Err(format!("another mod dresses them ({})", given.place));
                }
                unless.push(given.place.to_string());
                *odds *= 1.0 - given.chance.unwrap_or(0.0) / 100.0;
            }
        }
        let name = rule.chooses_for(game, person);
        let Shared {
            suited,
            uniforms,
            entries,
            whys,
        } = shared;
        let races = person.races(game).iter().map(|race| race.id).collect();
        let alike = (number, races, person.is_female());
        let able = suited.entry(alike.clone()).or_insert_with(|| {
            let things = rule.things(what).iter().copied();
            let fitting = things.filter(|id| suits_person(game, rule, person, *id));
            let fitting = fitting.map(|id| (rule.fit(game, looks(game, person), id), id));
            fitting.collect()
        });
        let mut able = able.clone();
        if what == What::Outfit {
            let made = self.made.of(game, (number, rule), person);
            if !rule.under(game).is_empty() {
                // One that has the cloak already is as good as one that is made.
                let has_it = |(_, id): &(Fit, Id)| rule.has_over(game, *id);
                if !made.is_empty() {
                    able.clear();
                } else if able.iter().any(has_it) {
                    able.retain(has_it);
                }
            }
            let made = made.into_iter();
            able.extend(made.map(|id| (rule.fit(game, looks(game, person), id), id)));
        }
        let suited = rule.suits(game, person);
        let is_there = !able.is_empty();
        able = rule.best_for(game, suited, able, |(_, id)| *id);
        if able.is_empty() {
            let about = (game, rule.rule, rule.kinds);
            let for_others = |id: &Id| suits::rank(about, suited, *id) == Rank::Not;
            let combine = rule.combine.iter().filter(|_| what == What::Outfit);
            let mut all = rule.things(what).iter().chain(combine);
            if is_there || all.all(for_others) {
                return Err(suits::NOTHING.into());
            }
            let why = whys.entry(alike).or_insert_with(|| {
                let combine = rule.combine.iter().filter(|_| what == What::Outfit);
                let mut things = rule.things(what).iter().chain(combine);
                if things.any(|id| lacks_mesh(game, person, *id)) {
                    return "would be invisible, because meshes are missing";
                }
                let mut all = rule.things(what).iter().chain(&rule.combine);
                if all.any(|id| rule.fit(game, looks(game, person), *id) == Fit::Bare) {
                    return "all that would fit leaves more of the body bare than it covers";
                }
                let suits = |id: &Id| suits_person(game, rule, person, *id);
                let is_made = || what == What::Outfit && rule.combine.iter().any(suits);
                match is_made() {
                    false => "has a race or sex that none of these is made for",
                    true if rule.rule.by_kind => FEW,
                    true => "none of these pieces fits their race, sex and clothes",
                }
            });
            return Err((*why).into());
        }
        let names = match what {
            What::Outfit => &rule.rule.outfits,
            What::Sleep => &rule.rule.sleep_outfits,
            What::Piece => &rule.rule.pieces,
        };
        for (_, id) in &able {
            entries.entry((number, *id)).or_insert_with(|| {
                let home = game.home(*id).map(|home| &*home.name);
                let mut names = names.iter().chain(&rule.rule.mods);
                Entry {
                    id: chance_id(game, *id),
                    home: home.filter(|home| names.any(|name| same(name, home))),
                    of_mod: home.is_some_and(|home| !OF_THE_GAME.iter().any(|one| same(one, home))),
                }
            });
        }
        let entry = |id: &Id| &entries[&(number, *id)];
        let uniform = (rule.army(person), name.clone());
        let on_body = |id: Id| {
            let outfit = game.outfit(id);
            let armors = outfit.map_or(Vec::new(), |outfit| bodies(game, outfit));
            armors.into_iter().map(|armor| armor.id)
        };
        let with = |id: &Id| {
            let things = on_body(*id).chain([*id]);
            things.flat_map(|id| uniforms.get(&id).into_iter().flatten())
        };
        if rule.rule.uniform {
            able.retain(|(_, id)| {
                let is_foe = |(army, _): &(Option<Id>, _)| army.is_some() && *army != uniform.0;
                uniform.0.is_none() || !with(id).any(is_foe)
            });
            if able.is_empty() {
                return Err("would look like the other army".into());
            }
            // The same for women and men, also if it fits only one of them well.
            let is_ours = |(_, id): &(Fit, Id)| with(id).any(|one| *one == uniform);
            if able.iter().any(is_ours) {
                able.retain(is_ours);
            } else if let Some(all) = self.made.shared.get(&(number, name.clone())) {
                // So the first one takes what suits the most of them.
                let looks = all.iter();
                let looks = looks.filter_map(|(race, female)| Some((game.race(*race)?, *female)));
                let looks: Vec<_> = looks.collect();
                let suited = |id| {
                    looks
                        .iter()
                        .filter(|look| suits(game, rule, **look, id))
                        .count()
                };
                let suited: Vec<_> = able.iter().map(|(_, id)| suited(*id)).collect();
                let (most, mut suited) = (suited.iter().max().copied(), suited.iter());
                able.retain(|_| suited.next().copied() == most);
            }
        }
        let best = able.iter().map(|(fit, _)| *fit).min();
        able.retain(|(fit, _)| Some(*fit) == best);
        let mut able: Vec<_> = able.into_iter().map(|(_, id)| id).collect();
        // Those that already have this uniform are the only ones left then.
        if rule.rule.uniform && able.iter().any(|id| with(id).next().is_none()) {
            able.retain(|id| with(id).next().is_none());
        }
        let warm = &self.made.warm;
        if what == What::Outfit && warm.is_for(game, (number, rule), person) {
            able = warm.choose(game, rule, able);
        }
        if what == What::Outfit && leaders::is_one(game, rule, person) {
            able = leaders::best_of(game, able);
        }
        if what == What::Piece {
            // What the person has on already, as far as it is known.
            let nothing = Worn::default();
            let own = self.worn.get(&person.npc.id).unwrap_or(&nothing);
            let others = given(What::Outfit).filter(|_| !own.first);
            let mut has: Vec<_> = others.map(|given| (given.thing, given.fits)).collect();
            let replaced = any(has.iter().map(|(_, fits)| *fits));
            let outfit = own.outfit.or(person.outfit());
            has.extend(outfit.map(|id| (id, replaced.map(|is| !is))));
            has.extend(own.or.iter().map(|id| (*id, None)));
            has.extend(own.pieces.iter().map(|id| (*id, Some(true))));
            has.extend(given(What::Piece).map(|given| (given.thing, given.fits)));
            if somebody.placeholder {
                // It gets what the one that is picked gets as well, but only one outfit.
                let picks = self.picks(person.npc.id).iter();
                for worn in picks.filter_map(|pick| self.worn.get(&pick.id)) {
                    has.extend(worn.pieces.iter().map(|id| (*id, Some(true))));
                    if own.outfit.is_none() {
                        has.extend(worn.outfit.iter().chain(&worn.or).map(|id| (*id, None)));
                    }
                }
            }
            // Whether it puts these on is up to the game, but the same thing twice is too much.
            let carries: Vec<_> = person.carries().collect();
            let has = has
                .iter()
                .map(|(thing, fits)| (covers(game, *thing), *fits));
            let has: Vec<_> = has.collect();
            let carries = carries.iter();
            let carries: Vec<_> = carries
                .map(|(thing, fits)| (*thing, covers(game, *thing), *fits))
                .collect();
            let in_the_way = |id: Id| {
                let worn = has.iter();
                let worn = worn.map(|(thing, fits)| all([*fits, hits(game, thing, id)]));
                let carried = carries.iter().map(|(own, thing, fits)| match *own == id {
                    true => *fits,
                    false => all([None, hits(game, thing, id)]),
                });
                any(worn.chain(carried))
            };
            if rule.rule.auto.top.is_some() {
                // A helmet looks odd with a dress.
                let main = outfit.and_then(|id| rule.kinds.worn_as(game, game.outfit(id)?));
                let is_armor = matches!(main, Some(Main::Heavy | Main::Light | Main::Strong));
                let is_helmet = |id: Id| {
                    let style = rule.kinds.kind(id).and_then(|kind| kind.style);
                    let class = game.armor(id).map_or(2, |armor| rule.kinds.class(armor));
                    // A leather hat is no armor, and a mask of steel is.
                    style == Some("helmet") || class == 1 || class == 0 && style == Some("mask")
                };
                able.retain(|id| is_armor || !is_helmet(*id));
            }
            let free = able.iter().map(|id| (*id, in_the_way(*id)));
            let mut free: Vec<_> = free.filter(|(_, is)| *is != Some(true)).collect();
            // The hats of the game are for those whom none of a mod fits.
            if rule.rule.auto.top.is_some() && free.iter().any(|(id, _)| entry(id).of_mod) {
                free.retain(|(id, _)| entry(id).of_mod);
            }
            if free.iter().any(|(_, is)| *is == Some(false)) {
                free.retain(|(_, is)| *is == Some(false));
            } else {
                unless.push("it has something else for the same place".into());
            }
            able = free.into_iter().map(|(id, _)| id).collect();
        }
        // A whole mod counts as one thing, or one with many outfits would win nearly always.
        let chance = |(at, thing): (usize, &Id)| {
            let Entry { id, home, .. } = entry(thing);
            let own = by_chance(&name, id);
            let whole = home.map_or(own, |home| by_chance(&name, home));
            (Reverse((whole, own)), at)
        };
        let mut order: Vec<_> = able.iter().enumerate().map(chance).collect();
        // What is made of pieces is another one at each turn anyway.
        let is_free = what == What::Outfit && !rule.rule.uniform;
        let turn = rule.turn(person) % able.len().max(1);
        let best = (!order.is_empty()).then(|| able[order.select_nth_unstable(turn).1.1]);
        let is_ours = best.is_some_and(|id| combine::is_ours(game, id));
        let more = is_free && (able.len() > 1 || is_ours);
        if let Some(best) = best.filter(|_| rule.rule.uniform) {
            for id in on_body(best).chain([best]) {
                uniforms.entry(id).or_default().insert(uniform.clone());
            }
        }
        let best = best.map(|best| (best, more));
        best.ok_or_else(|| "has something for the same place already".into())
    }
}

/// What a bow or a crossbow needs: iron arrows or steel bolts.
fn arrows(game: &Game, thing: Id) -> Option<Id> {
    let arrows = match game.weapon(thing)?.held {
        7 => "0x1397D~Skyrim.esm",
        9 => "0xBB3~Dawnguard.esm",
        _ => return None,
    };
    game.find(arrows)
}

/// If a piece needs a place of the body that an outfit or another piece has. "Maybe" if the game
/// picks the pieces of the outfit. The same weapon twice is too much as well.
fn overlaps(game: &Game, thing: Id, piece: Id) -> Fits {
    hits(game, &covers(game, thing), piece)
}

/// What the game may take for each piece of this thing, and the places that it has.
fn covers(game: &Game, thing: Id) -> Vec<Vec<(Id, u32)>> {
    let items = match game.outfit(thing) {
        Some(outfit) => &outfit.items,
        None => &vec![thing],
    };
    let slots = |id: Id| (id, game.armor(id).map_or(0, |armor| armor.slots));
    let covers = |id: &Id| game.things(*id).into_iter().map(slots).collect();
    items.iter().map(covers).collect()
}

fn hits(game: &Game, covers: &[Vec<(Id, u32)>], piece: Id) -> Fits {
    let slots = game.armor(piece).map_or(0, |armor| armor.slots);
    let hits = |(id, own): &(Id, u32)| *id == piece || own & slots != 0;
    any(covers.iter().map(|all| each(all, hits)))
}

pub fn find<'a>(
    game: &'a Game,
    adults: &Adults,
    rule: &'a Rule,
    kinds: &'a Kinds,
    problems: &mut Vec<String>,
) -> Found<'a> {
    let mut problem = |text| {
        let text = format!("Rule \"{}\": {text}", rule.name);
        if !problems.contains(&text) {
            problems.push(text);
        }
    };
    let mut outfits = |names: &[String]| {
        let mut outfits = Vec::new();
        for name in names {
            if let Some(plugin) = game.plugin(name) {
                let of_plugin = outfits_of(game, &plugin.name);
                if of_plugin.is_empty() {
                    problem(format!("{name} brings no outfits."));
                }
                outfits.extend(of_plugin);
                continue;
            }
            if absent(game, name).is_some() {
                continue;
            }
            let Some(outfit) = game.find(name).and_then(|id| game.outfit(id)) else {
                problem(not_there("outfit", name));
                continue;
            };
            let name = &outfit.editor_id;
            if let Some(why) = is_unfit(game, outfit) {
                problem(format!("The outfit {name} {why}."));
                continue;
            }
            if is_bare(game, outfit) {
                problem(format!("The outfit {name} has nothing for the body."));
            }
            outfits.push(outfit.id);
        }
        outfits
    };
    // Who chooses by pictures does not know what is a single piece, and can leave out what somebody
    // has already.
    let is_there = |name: &&String| {
        let id = game.find(name).filter(|_| !is_plugin(name));
        !id.is_some_and(|id| kinds.is_for_nobody(game, id))
    };
    let (there, nobody): (Vec<_>, Vec<_>) = rule.outfits.iter().partition(is_there);
    let single = |name: &&String| game.find(name).and_then(|id| game.armor(id)).is_some();
    let (single, whole): (Vec<_>, Vec<_>) = there.into_iter().partition(single);
    let whole: Vec<_> = whole.into_iter().cloned().collect();
    let (mut outfits, sleep_outfits) = (outfits(&whole), outfits(&rule.sleep_outfits));
    for name in nobody {
        let named = game.find(name).map(|id| named(game, id).name);
        let name = named.as_deref().unwrap_or(name);
        problem(format!("{name} is turned off, so nobody gets it."));
    }
    let mut pieces = Vec::new();
    for name in rule.pieces.iter().filter(|n| absent(game, n).is_none()) {
        let Some(id) = game.find(name) else {
            problem(not_there("piece", name));
            continue;
        };
        match is_no_piece(game, id) {
            Some(why) => problem(format!("The piece {name} {why}.")),
            None => pieces.push(id),
        }
    }
    let for_creatures = |id: &Id| {
        let tag = kinds.tag(*id);
        tag.is_some_and(|tag| tag.owner == Some(For::Creatures))
    };
    let all = rule.outfits.iter().chain(&rule.combine).chain(&rule.pieces);
    let all = all.filter_map(|name| game.find(name)).filter(for_creatures);
    for id in all.collect::<BTreeSet<_>>() {
        let name = named(game, id).name;
        problem(format!(
            "{name} is made for creatures and not for people. It can look broken on them."
        ));
    }
    let single: Vec<_> = single.into_iter().cloned().collect();
    let named = single.iter().filter_map(|name| game.find(name)).collect();
    let mut combine = combine::pieces(game, &[&rule.combine[..], &single].concat(), &mut problem);
    for armor in single
        .iter()
        .filter_map(|name| game.armor(game.find(name)?))
    {
        combine.extend(combine::shoes(game, armor));
    }
    let by_kind = everyone::things(game, rule, kinds);
    outfits.extend(by_kind.0);
    combine.extend(by_kind.1);
    // Else there is a sentence for each name about what is wrong with it.
    let names = [
        &rule.outfits,
        &rule.combine,
        &rule.sleep_outfits,
        &rule.pieces,
    ];
    if names.iter().all(|names| names.is_empty()) && !rule.by_kind {
        problem("There is nothing to give, so the rule does nothing.".into());
    }
    let mut group = |who| group(game, adults, who, kinds, &mut problem);
    let all = [&outfits, &combine, &pieces];
    let places = suits::places(rule, kinds, all.into_iter().flatten());
    Found {
        outfits,
        combine,
        named,
        sleep_outfits,
        pieces,
        who: group(&rule.who),
        except: group(&rule.except),
        armies: match rule.uniform {
            true => groups::factions(game, groups::ARMIES).unwrap_or_default(),
            false => Vec::new(),
        },
        places,
        kinds,
        rule,
    }
}

fn group<'a>(
    game: &Game,
    adults: &Adults,
    who: &'a Who,
    kinds: &'a Kinds,
    problem: &mut impl FnMut(String),
) -> Group<'a> {
    let mut ids = |names: &[String], what: &str, kind: &[u8; 4]| -> Vec<_> {
        let ids: Vec<_> = names.iter().map(|name| game.find(name)).collect();
        for (name, id) in names.iter().zip(&ids) {
            match id {
                None if absent(game, name).is_some() => (),
                None => problem(not_there(what, name)),
                Some(id) if game.is_npc(*id) && !adults.contains_key(id) => problem(format!(
                    "{name} is not surely an adult, so no rule can be about them."
                )),
                Some(id) if game.kind(*id) != Some(*kind) => {
                    problem(format!("{name} is no {what}."));
                }
                _ => (),
            }
        }
        ids
    };
    let [races, classes, factions] = [
        ids(&who.races, "race", b"RACE"),
        ids(&who.classes, "class", b"CLAS"),
        ids(&who.factions, "faction", b"FACT"),
    ];
    ids(&who.keywords, "keyword", b"KYWD");
    let npcs = ids(&who.npcs, "NPC", b"NPC_");
    for name in who.plugins.iter().filter(|name| !is_plugin(name)) {
        problem(format!("The plugin {name} is not there."));
    }
    for tag in who.tags.iter().filter(|tag| !tags::is_one(tag)) {
        problem(format!("There is no tag with the name {tag}."));
    }
    let mut groups = Vec::new();
    for name in &who.groups {
        let Some(factions) = groups::factions(game, name) else {
            problem(format!("There is no group with the name {name}."));
            groups.push(None);
            continue;
        };
        // One that is not in this game fits nobody, and not everybody.
        groups.extend(factions.into_iter().map(Some).chain([None]));
    }
    let forms = [races, classes, factions, groups];
    let keywords = who.keywords.iter().map(|name| name.to_lowercase());
    Group {
        forms,
        keywords: keywords.collect(),
        npcs,
        kinds,
        who,
    }
}
