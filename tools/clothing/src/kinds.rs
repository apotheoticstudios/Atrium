//! What type of clothes something is, whom it is made for, and what goes together: armor by its
//! record, and all else by its name, its keywords and its price. Where the lines are is taken from
//! the clothes of the game itself.
use crate::combine::{BODY, FEET, HANDS_AND_FEET, HEAD, JEWELLERY, is_ours, slots, to_combine};
use crate::covers::Covering;
use crate::fit::Meshes;
use crate::person::{Person, all, any, same};
use crate::rules::{armors, can_give};
use crate::spid::can_name;
use crate::suits::{self, Suits};
use crate::tags::{self, Said, Tags};
pub use crate::types::{For, Kind, Main, words};
use crate::types::{
    MODERN, ON_TOP, OWNERS, cloth_of, has, is_for_creatures, is_foreign, is_garment, is_modern,
    is_no_clothes, is_not_real, is_robe, is_skimpy, is_underwear, owner_of, style_in, style_of,
    work_of,
};
use atrium_plugins::{Armor, Game, Id, Npc, Outfit};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::{Arc, RwLock};

/// What the game calls the place for undergarments, 52.
pub const BELOW_CLOTHES: u32 = 1 << 22;

/// What people can wear from the game. Strong armor counts as heavy or light there.
pub const WORN: [Main; 5] = [
    Main::Heavy,
    Main::Light,
    Main::Robes,
    Main::Fine,
    Main::Simple,
];

/// What the user says about a mod or a thing. `None` is for nobody.
pub type Decided = BTreeMap<String, Option<Kind>>;

/// Everybody wears their things already.
pub const OF_THE_GAME: [&str; 5] = [
    "Skyrim.esm",
    "Update.esm",
    "Dawnguard.esm",
    "HearthFires.esm",
    "Dragonborn.esm",
];

const STRONG: [&str; 6] = [
    "daedric",
    "dragonplate",
    "dragonscale",
    "ebony",
    "glass",
    "stalhrim",
];

/// Content of the Creation Club that is a relic: Wraithguard, the Gray Cowl, Lord's Mail and the
/// armor of the Divine Crusader. What else comes from there are sets that anybody can have.
const RELICS: [&str; 4] = ["bgssse008", "bgssse020", "bgssse021", "mtysse001"];

const UNSURE: &str = "nothing in its name says what it is";
const TREASURE: &str = "it is one of a kind, such as an artifact or something for a quest";
const MIXED: &str = "it has pieces of several types";
const NOBODY: &str = "you said that it is for nobody";

/// What a keyword says.
#[derive(Clone, Copy, PartialEq)]
enum Label {
    Cloth,
    Rich,
    Poor,
    Strong,
    Treasure,
}

/// By plugins and by reasons.
type Unsure = HashMap<String, BTreeMap<&'static str, Vec<Id>>>;

/// What somebody is, and what suits them.
type About = (Arc<Tags>, Suits);

/// What is known about a piece or an outfit.
#[derive(Clone, Debug)]
pub struct Tag {
    pub kind: Result<Kind, &'static str>,
    pub owner: Option<For>,
    words: Vec<String>,
    /// Of armor.
    class: usize,
    /// It goes with skimpy clothes only.
    pub private: bool,
    /// How many words of its name it shares with the clothes in its mod that fit it best.
    best: usize,
    /// Whom it is made for, by its place in the list of `suits.rs`.
    pub suits: Option<usize>,
}

/// What a mod has.
#[derive(Clone, Debug, Default)]
pub struct Stock {
    pub outfits: Vec<Id>,
    /// Single pieces for the body.
    pub bodies: Vec<Id>,
    /// What goes with them: gloves, shoes, skirts, and all that goes on top.
    pub parts: Vec<Id>,
    /// What is not made for people.
    pub creatures: Vec<Id>,
    /// How many things are no clothes at all.
    pub left_out: usize,
}

pub struct Kinds {
    labels: HashMap<Id, Label>,
    /// The price of fine clothes.
    fine: u32,
    /// How good strong light and heavy armor is.
    strong: [u32; 2],
    /// By mods in lower case, and things.
    mods: HashMap<String, Option<Kind>>,
    things: HashMap<Id, Option<Kind>>,
    tags: HashMap<Id, Tag>,
    /// By mods in lower case.
    stock: HashMap<String, Stock>,
    /// The clothes of a mod that have no type, and why.
    pub unsure: Unsure,
    /// Of outfits.
    worn: HashMap<Id, Main>,
    /// Pieces for the body that several people have, by their names.
    shared: HashSet<Id>,
    /// Pieces that only one person has, who is from the same mod, such as the clothes of a follower.
    of_one: HashMap<Id, Id>,
    /// What many people wear without any rules, by its meshes.
    common: HashMap<Vec<Id>, Id>,
    pub meshes: Meshes,
    pub owners: Owners,
    /// How often the user wanted something else for one person.
    pub turns: HashMap<Id, usize>,
    /// What the user says about people.
    pub said: HashMap<Id, Said>,
    /// By the IDs of a person. To find them takes some time, and many rules ask.
    people: RwLock<HashMap<Vec<Id>, About>>,
    /// Only if the user wants no others.
    pub covering: Option<Covering>,
}

impl Kinds {
    /// If a rule may choose this for somebody by itself. Of an outfit that we made, each piece counts.
    pub fn covers(&self, game: &Game, thing: Id, female: bool) -> bool {
        self.covering.as_ref().is_none_or(|covering| {
            let ours = game.outfit(thing).filter(|_| is_ours(game, thing));
            let mut all = ours
                .map_or(&[][..], |ours| &ours.items)
                .iter()
                .chain([&thing]);
            !all.any(|id| covering.too_little.contains(&(*id, female)))
        })
    }

    /// What this person is, as the user says or as the game shows it, and what suits them.
    pub fn about(&self, game: &Game, person: &Person) -> About {
        let known = |all: &HashMap<_, _>| all.get(&person.ids).cloned();
        if let Some(about) = known(&self.people.read().unwrap()) {
            return about;
        }
        let tags = tags::of(game, person, self.said.get(&person.npc.id));
        let suits = Suits::new(&tags);
        let about = (Arc::new(tags), suits);
        let mut all = self.people.write().unwrap();
        all.insert(person.ids.clone(), about.clone());
        about
    }

    /// If clothes that are made for these are made for this person. What the user says about their
    /// work counts more than the factions.
    pub fn is_for(&self, game: &Game, owner: For, person: &Person) -> bool {
        let tag = match owner {
            For::Some(at) => OWNERS[at].tag(),
            _ => None,
        };
        let has = |tag| self.about(game, person).0.has(tag);
        let said = self.said.get(&person.npc.id);
        match tag {
            Some(tag) if said.is_some_and(|said| said.work.is_some()) => has(tag),
            _ => self.owners.has(owner, person) || tag.is_some_and(has),
        }
    }

    pub fn read(game: &Game, decided: &Decided) -> Self {
        let mut kinds = Self {
            labels: labels(game),
            fine: u32::MAX,
            strong: [u32::MAX; 2],
            mods: HashMap::new(),
            things: HashMap::new(),
            tags: HashMap::new(),
            stock: HashMap::new(),
            unsure: HashMap::new(),
            worn: HashMap::new(),
            shared: shared(game),
            of_one: of_one(game),
            common: common(game),
            meshes: Meshes::default(),
            owners: Owners::new(game),
            turns: HashMap::new(),
            said: HashMap::new(),
            people: RwLock::default(),
            covering: None,
        };
        for (name, kind) in decided {
            // One of a mod that is gone does not matter.
            match game.find(name) {
                Some(id) => drop(kinds.things.insert(id, *kind)),
                None => drop(kinds.mods.insert(name.to_lowercase(), *kind)),
            }
        }
        let of_game = |armor: &&Armor| {
            let home = game.home(armor.id);
            armor.slots & BODY != 0
                && home.is_some_and(|home| OF_THE_GAME.iter().any(|name| same(name, &home.name)))
        };
        let of_game: Vec<_> = game.armors().filter(of_game).collect();
        let rich = of_game.iter().filter(|a| kinds.says(a, Label::Rich));
        let fine = low(rich.map(|armor| armor.price).collect());
        let strong = [0, 1].map(|weight| {
            let own = of_game.iter().filter(|armor| armor.weight == weight);
            let own = own.filter(|armor| kinds.says(armor, Label::Strong));
            low(own.map(|armor| armor.rating).collect())
        });
        (kinds.fine, kinds.strong) = (fine, strong);
        kinds.fill(game);
        for outfit in game.outfits() {
            if let Some(kind) = kinds.worn_as(game, outfit) {
                kinds.worn.insert(outfit.id, kind);
            }
        }
        kinds
    }

    /// Sorts what the game and the mods bring.
    fn fill(&mut self, game: &Game) {
        let mut armors: BTreeMap<&str, Vec<&Armor>> = BTreeMap::new();
        for armor in game.armors() {
            if let Some(home) = game.home(armor.id) {
                armors.entry(&home.name).or_default().push(armor);
            }
        }
        let people = people(game);
        let wearers: Vec<_> = people.iter().filter_map(|id| game.race(*id)).collect();
        let named = Named::new(game);
        // The name has to stand in our plugin, and Skyrim reads other letters differently there.
        for (home, all) in armors.into_iter().filter(|(home, _)| home.is_ascii()) {
            let mut stock = Stock::default();
            let is_piece = |armor: &&&Armor| armor.slots != 0 && game.can_have(armor.id);
            stock.left_out = all.iter().filter(is_piece).count();
            let all: Vec<_> = all.into_iter().filter(|a| is_clothes(game, a)).collect();
            stock.left_out -= all.iter().filter(is_piece).count();
            // A mod of bikinis does not say it with each piece, but one odd thing says nothing.
            let bodies = all.iter().filter(|armor| armor.slots & BODY != 0);
            let bodies: Vec<_> = bodies.collect();
            let bare = bodies.iter().filter(|a| is_skimpy_one(a)).count();
            let is_bare = is_skimpy(home) || bare > 2 && bare * 5 >= bodies.len() * 2;
            let modern = all.iter().filter(|a| names(a).iter().any(|w| is_modern(w)));
            let modern = modern.count();
            let is_new = modern > 2 && modern * 5 >= all.len() * 2;
            for armor in &all {
                let mut tag = self.tag_of(game, armor, is_bare, is_new);
                let words = |list: &[Vec<String>]| list.iter().any(|w| is_for_creatures(w));
                let is_worn = || wearers.iter().any(|race| game.can_wear(race, armor));
                if words(&names(armor)) || !wearers.is_empty() && !is_worn() {
                    tag.owner = Some(For::Creatures);
                } else if let Some(one) = named.of(&armor.name) {
                    tag.owner = Some(For::One(one));
                } else if let (None, Some(one)) = (tag.owner, self.of_one.get(&armor.id)) {
                    tag.owner = Some(For::One(*one));
                }
                self.tags.insert(armor.id, tag);
            }
            let mut all = to_combine(game, all);
            if OF_THE_GAME.iter().any(|name| same(name, home)) {
                for armor in &mut all {
                    let usual = self.common.get(&armor.addons);
                    let is_here = |id: &&Id| game.home(**id).is_some_and(|own| own.name == home);
                    let usual = usual.filter(is_here).and_then(|id| game.armor(*id));
                    *armor = usual.unwrap_or(*armor);
                }
            }
            let bodies: Vec<_> = all
                .iter()
                .filter(|armor| armor.slots & BODY != 0)
                .map(|armor| self.tags[&armor.id].clone())
                .collect();
            for armor in all {
                let Some(tag) = self.tags.get_mut(&armor.id) else {
                    continue;
                };
                if tag.owner == Some(For::Creatures) {
                    stock.creatures.push(armor.id);
                    continue;
                }
                if armor.slots & BODY != 0 {
                    match tag.kind {
                        Ok(_) => stock.bodies.push(armor.id),
                        Err(why) => add(&mut self.unsure, home, why, armor.id),
                    }
                    continue;
                }
                let own = || bodies.iter().filter(|body| body.class == tag.class);
                if tag.kind == Err(UNSURE) {
                    // It is what the clothes are that it is made for.
                    let main = |body: &Tag| body.kind.ok()?.main;
                    let mains: BTreeSet<_> = own().filter_map(main).collect();
                    let like = own().max_by_key(|body| alike(body, tag));
                    let like = like.filter(|body| alike(body, tag) > 0).and_then(main);
                    let only = mains.first().copied().filter(|_| mains.len() == 1);
                    let main = like.or(only).unwrap_or(Main::Simple);
                    let names = [tag.words.clone()];
                    tag.kind = Ok(Kind {
                        style: style_in(main, &names, is_new),
                        skimpy: tag.private,
                        main: Some(main),
                    });
                    tag.suits = suits_of(tag.kind, false, work_of(&tag.words));
                }
                tag.best = own().map(|body| alike(body, tag)).max().unwrap_or(0);
                match tag.kind {
                    Ok(_) => stock.parts.push(armor.id),
                    Err(why) => add(&mut self.unsure, home, why, armor.id),
                }
            }
            self.stock.insert(home.to_lowercase(), stock);
        }
        let mut outfits: Vec<_> = game.outfits().filter(|o| !is_ours(game, o.id)).collect();
        outfits.sort_by_key(|outfit| outfit.id);
        for outfit in outfits {
            // The pieces of an outfit that SPID cannot name can still be in one of ours.
            let Some(home) = game.home(outfit.id).filter(|home| can_name(&home.name)) else {
                continue;
            };
            if !can_give(game, outfit) {
                if !is_for_people(game, outfit) {
                    self.stock
                        .entry(home.name.to_lowercase())
                        .or_default()
                        .left_out += 1;
                }
                continue;
            }
            let tag = self.of_outfit(game, outfit);
            let stock = self.stock.entry(home.name.to_lowercase()).or_default();
            match tag.kind {
                _ if tag.owner == Some(For::Creatures) => stock.creatures.push(outfit.id),
                Ok(_) => stock.outfits.push(outfit.id),
                Err(why) => add(&mut self.unsure, &home.name, why, outfit.id),
            }
            self.tags.insert(outfit.id, tag);
        }
    }

    /// What a mod has.
    pub fn stock(&self, plugin: &str) -> Option<&Stock> {
        self.stock.get(&plugin.to_lowercase())
    }

    /// What is known about a piece or an outfit. Nothing if it is no clothes.
    pub fn tag(&self, thing: Id) -> Option<&Tag> {
        self.tags.get(&thing)
    }

    pub fn kind(&self, thing: Id) -> Option<Kind> {
        self.tag(thing)?.kind.ok()
    }

    /// What people wear who have this outfit from the game or a mod. There is always an answer if
    /// there is something for the body: what is neither fine nor a robe is simple.
    pub fn worn(&self, outfit: Id) -> Option<Main> {
        self.worn.get(&outfit).copied()
    }

    /// If this is nothing special, so that a slider can give it to more people.
    pub fn is_common(&self, game: &Game, thing: Id) -> bool {
        let armor = game.armor(thing);
        armor.is_some_and(|armor| self.common.get(&armor.addons) == Some(&thing))
            && self.tag(thing).is_some_and(|tag| tag.owner.is_none())
    }

    /// Somebody with a name whose clothes nobody else has, such as a general or a jester, or who
    /// has none that this can see.
    pub fn has_own_look(&self, game: &Game, person: &Person) -> bool {
        let outfit = person.outfit().and_then(|id| game.outfit(id));
        let bodies = outfit.map_or(Vec::new(), |outfit| bodies(game, outfit));
        person.is_unique() == Some(true)
            && bodies.iter().all(|armor| !self.shared.contains(&armor.id))
    }

    /// If somebody has this outfit or piece on already whom it is made for, and nobody else.
    pub fn is_at_home(&self, game: &Game, thing: Id) -> bool {
        let bodies = on_body(game, thing);
        bodies.iter().any(|one| self.of_one.contains_key(&one.id))
    }

    /// If this person wears what their own faction or race has, such as the armor of a guard.
    pub fn has_uniform(&self, game: &Game, person: &Person) -> bool {
        let outfit = person.outfit().and_then(|id| game.outfit(id));
        let bodies = outfit.map_or(Vec::new(), |outfit| bodies(game, outfit));
        let all = bodies.iter().filter(|a| !self.of_one.contains_key(&a.id));
        let mut all = all.filter_map(|armor| self.tag(armor.id)?.owner);
        all.any(|owner| self.is_for(game, owner, person))
    }

    /// If these are parts of one set, and how good they go together. Less is better. What goes with
    /// other clothes of its mod does not, and of other mods only shoes, so that nobody is barefoot.
    pub fn together(&self, body: Id, part: &Armor, is_foreign: bool) -> Option<usize> {
        let (Some(body), Some(tag)) = (self.tag(body), self.tag(part.id)) else {
            return Some(0);
        };
        let [ours, its] = [body, tag].map(|tag| tag.kind.ok().unwrap_or_default());
        let is_other = self.is_picked(part.id) && ours.main != its.main;
        if tag.private && !ours.skimpy || is_other {
            return None;
        }
        let is_new = |kind: Kind| kind.style == Some(MODERN);
        if is_foreign && is_new(its) && !is_new(ours) {
            return None;
        }
        // Leggings are no shoes.
        if is_foreign && part.slots & slots(&[37]) == 0 {
            return None;
        }
        let is_shoe = part.slots & FEET != 0;
        // Thousands of pairs come here, and to find the style of one takes the longest.
        let style = |kind: Kind, tag: &Tag| {
            let main = ours.main.unwrap_or(Main::Simple);
            kind.style
                .filter(|_| kind.main == ours.main)
                .or_else(|| style_of(main, std::slice::from_ref(&tag.words)))
        };
        let styles = || Some((style(ours, body)?, style(its, tag)?));
        if is_foreign {
            let is_same = styles().is_some_and(|(own, other)| own == other);
            return Some(if is_same { 60 } else { 70 });
        }
        let alike = alike(body, tag);
        // A crown is for fine clothes and robes, or part of a set.
        if its.style == Some("circlet") && body.class < 2 && alike == 0 {
            return None;
        }
        // Of armor it is what it is made of, but a skirt and a shirt can go together.
        let differs = || tag.class < 2 && styles().is_some_and(|(own, other)| own != other);
        match alike < tag.best || differs() {
            false => Some(20 - alike.min(20)),
            true => is_shoe.then_some(50),
        }
    }

    fn says(&self, armor: &Armor, label: Label) -> bool {
        let labels = armor.keywords.iter().filter_map(|id| self.labels.get(id));
        labels.into_iter().any(|one| *one == label)
    }

    /// 0 is light armor, 1 heavy, and 2 cloth. Many clothes of mods are light armor that does not
    /// protect, because nobody changed that.
    pub fn class(&self, armor: &Armor) -> usize {
        match armor.weight {
            0 | 1 if armor.rating > 0 && !self.says(armor, Label::Cloth) => armor.weight as usize,
            _ => 2,
        }
    }

    /// What the user says about the mod of this thing.
    fn of_mod(&self, game: &Game, id: Id) -> Option<Option<Kind>> {
        let home = game.home(id)?;
        self.mods.get(&home.name.to_lowercase()).copied()
    }

    /// What the user says about this thing alone. A mod for nobody has nothing for anybody.
    fn of_thing(&self, game: &Game, id: Id) -> Option<Result<Kind, &'static str>> {
        if self.of_mod(game, id) == Some(None) {
            return Some(Err(NOBODY));
        }
        self.things.get(&id).map(|kind| kind.ok_or(NOBODY))
    }

    pub fn is_for_nobody(&self, game: &Game, id: Id) -> bool {
        self.of_thing(game, id) == Some(Err(NOBODY))
    }

    /// If the user said of this one thing what it is.
    pub fn is_picked(&self, id: Id) -> bool {
        self.things.contains_key(&id)
    }

    /// `is_bare` is if its mod has skimpy clothes, and `is_new` if it has modern ones.
    fn tag_of(&self, game: &Game, armor: &Armor, is_bare: bool, is_new: bool) -> Tag {
        let names = names(armor);
        let class = self.class(armor);
        let private = is_bare || is_skimpy_one(armor);
        let private = private || is_underwear(&armor.name) || is_underwear(&armor.editor_id);
        let own = self.sort(armor, &names, private);
        let plain = |main| match main {
            Main::Hats if class < 2 => Some("helmet"),
            Main::Hats => Some("hat"),
            _ => None,
        };
        let with_style = |kind: Kind| Kind {
            style: kind.style.or_else(|| {
                let main = kind.main?;
                style_in(main, &names, is_new).or(plain(main))
            }),
            ..kind
        };
        let is_chosen = self.is_picked(armor.id) || self.of_mod(game, armor.id).is_some();
        let kind = match (self.of_thing(game, armor.id), self.of_mod(game, armor.id)) {
            (Some(chosen), _) => chosen.map(with_style),
            // Whoever calls a whole mod fine does not mean its underwear and its rings.
            (_, Some(Some(all))) => match own {
                Ok(own)
                    if own
                        .main
                        .is_some_and(|main| !crate::types::CLOTHES.contains(&main)) =>
                {
                    Ok(own)
                }
                _ => Ok(with_style(Kind {
                    skimpy: all.skimpy || private,
                    ..all
                })),
            },
            _ if (self.says(armor, Label::Treasure) || is_relic(game, armor)) && !is_chosen => {
                Err(TREASURE)
            }
            _ => own.map(with_style),
        };
        let is_strong = class < 2 && style_of(Main::Strong, &names).is_some_and(is_strong);
        // Whoever chose a style knows better than the name.
        let chosen = self.things.get(&armor.id).copied().flatten();
        let by_name = chosen.is_none_or(|kind| kind.style.is_none());
        let work = names.iter().find_map(|words| work_of(words));
        let suits = suits_of(kind, is_strong && by_name, work.filter(|_| by_name));
        let is_fine = armor.slots & BODY != 0
            && kind.is_ok_and(|kind| kind.main == Some(Main::Fine))
            && !suits.is_some_and(suits::is_only_for_some);
        let suits = if is_fine { Some(suits::FINE) } else { suits };
        let words = names.into_iter().next().unwrap_or_default();
        Tag {
            suits,
            kind,
            owner: owner_of(&words, class < 2),
            words,
            class,
            private,
            best: 0,
        }
    }

    /// The category by the record and the names.
    fn sort(
        &self,
        armor: &Armor,
        names: &[Vec<String>],
        private: bool,
    ) -> Result<Kind, &'static str> {
        let class = self.class(armor);
        let is_body = armor.slots & BODY != 0;
        if !is_body && let Some(main) = on_top(armor, names) {
            return Ok(Kind::of(main));
        }
        let below = |name: &String| {
            is_underwear(name) || has(&words(name), &["bikini", "monokini", "microkini"])
        };
        if class == 2 && [&armor.name, &armor.editor_id].into_iter().any(below) {
            return Ok(Kind::of(Main::Under));
        }
        let kind = |main| {
            Ok(Kind {
                skimpy: private,
                ..Kind::of(main)
            })
        };
        // A robe stays one, also if its mod made it light armor.
        if is_body && class == 0 && names.iter().any(|words| is_robe(words)) {
            return kind(Main::Robes);
        }
        if class < 2 {
            let good = is_body && armor.rating >= self.strong[class];
            let good = good || self.says(armor, Label::Strong);
            return kind(match class {
                _ if good || style_of(Main::Strong, names).is_some_and(is_strong) => Main::Strong,
                0 => Main::Light,
                _ => Main::Heavy,
            });
        }
        if let Some(main) = names.iter().find_map(|words| cloth_of(words)) {
            return kind(main);
        }
        match () {
            () if self.says(armor, Label::Rich) => kind(Main::Fine),
            () if self.says(armor, Label::Poor) => kind(Main::Simple),
            () if is_body && armor.price >= self.fine => kind(Main::Fine),
            () if is_body && names.iter().any(|words| is_garment(words)) => kind(Main::Simple),
            () => Err(UNSURE),
        }
    }

    /// Of all that is for the body in it.
    fn of_outfit(&self, game: &Game, outfit: &Outfit) -> Tag {
        let bodies = bodies(game, outfit);
        let tags: Vec<_> = bodies.iter().filter_map(|a| self.tag(a.id)).collect();
        let name = words(&outfit.editor_id);
        let class = tags.first().map_or(2, |tag| tag.class);
        let mut owner = tags.iter().find_map(|tag| tag.owner);
        if is_for_creatures(&name) {
            owner = Some(For::Creatures);
        }
        let kinds = || tags.iter().map(|tag| tag.kind);
        let private = tags.iter().any(|tag| tag.private) || is_skimpy(&outfit.editor_id);
        let of_all = || {
            let kinds = kinds().collect::<Result<BTreeSet<_>, _>>()?;
            let mut mains = kinds.iter().map(|kind| kind.main);
            let first = mains.next().ok_or(UNSURE)?;
            if mains.any(|main| main != first) {
                return Err(MIXED);
            }
            let styles: BTreeSet<_> = kinds.iter().map(|kind| kind.style).collect();
            let style = styles.first().copied().flatten();
            let own = || style_of(first?, std::slice::from_ref(&name));
            Ok(Kind {
                main: first,
                skimpy: kinds.iter().any(|kind| kind.skimpy) || private,
                style: style.filter(|_| styles.len() == 1).or_else(own),
            })
        };
        let kind = match (self.of_thing(game, outfit.id), self.of_mod(game, outfit.id)) {
            (Some(chosen), _) => chosen,
            (_, Some(Some(all))) => {
                let below = kinds().any(|kind| {
                    kind == Err(NOBODY) || kind.is_ok_and(|kind| kind.main == Some(Main::Under))
                });
                match below {
                    true => of_all(),
                    false => Ok(Kind {
                        skimpy: all.skimpy || private,
                        style: all.style.or_else(|| of_all().ok()?.style),
                        ..all
                    }),
                }
            }
            _ => of_all(),
        };
        let suits = tags.iter().filter_map(|tag| tag.suits);
        let suits = suits.chain(suits_of(kind, false, work_of(&name)));
        Tag {
            suits: suits.min_by_key(|at| (!suits::is_only_for_some(*at), *at == suits::FINE)),
            kind,
            owner: owner.or_else(|| owner_of(&name, class < 2)),
            words: name,
            class,
            private,
            best: 0,
        }
    }

    /// What most of the pieces are that the game may pick for the body.
    pub fn worn_as(&self, game: &Game, outfit: &Outfit) -> Option<Main> {
        let mut counts: BTreeMap<Main, usize> = BTreeMap::new();
        for armor in bodies(game, outfit) {
            let kind = self.sort(armor, &names(armor), false);
            let main = match (self.class(armor), kind.ok().and_then(|kind| kind.main)) {
                (0, _) => Main::Light,
                (1, _) => Main::Heavy,
                (_, Some(main @ (Main::Robes | Main::Fine))) => main,
                _ => Main::Simple,
            };
            *counts.entry(main).or_default() += 1;
        }
        let most = counts.into_iter().max_by_key(|(_, count)| *count);
        most.map(|(kind, _)| kind)
    }
}

/// What makes armor strong stands first in the list of styles.
/// An amulet of Mara is not only for her priests.
fn suits_of(
    kind: Result<Kind, &'static str>,
    is_strong: bool,
    work: Option<&str>,
) -> Option<usize> {
    let is_one = |kind: &Kind| kind.main != Some(Main::Jewelry);
    suits::of(kind.ok().filter(is_one)?, is_strong, work)
}

fn is_strong(style: &str) -> bool {
    ["daedric", "dragon", "stalhrim", "ebony", "glass", "madness"].contains(&style)
}

/// What goes on top of the clothes, by what it is called and where it is worn.
fn on_top(armor: &Armor, names: &[Vec<String>]) -> Option<Main> {
    if armor.slots & HANDS_AND_FEET != 0 {
        return None;
    }
    // A fur is only a cloak if it is called one.
    let is = |main: &Main, words: &Vec<String>| {
        let style = style_of(*main, std::slice::from_ref(words));
        style.is_some_and(|style| style != "fur-cloak")
            || has(words, &["cloak", "cape", "mantle"]) && *main == Main::Cloaks
    };
    let by_name = names
        .iter()
        .find_map(|words| ON_TOP.iter().find(|main| is(main, words)));
    let places = [(HEAD, Main::Hats), (JEWELLERY, Main::Jewelry)];
    let by_place = || {
        let one = places.iter().find(|(slots, _)| armor.slots & slots != 0);
        one.map(|(_, main)| *main)
    };
    by_name.copied().or_else(by_place)
}

/// The name, and then the EditorID, which can be the one of a copy. The other way round if the name
/// is in another language.
fn names(armor: &Armor) -> Vec<Vec<String>> {
    let mut names = [&armor.name, &armor.editor_id];
    if is_foreign(&armor.name) {
        names.reverse();
    }
    let names = names.into_iter().filter(|name| !name.is_empty());
    names.map(|name| words(name)).collect()
}

fn is_skimpy_one(armor: &Armor) -> bool {
    is_skimpy(&armor.name) || is_skimpy(&armor.editor_id)
}

/// How many words both have.
fn alike(a: &Tag, b: &Tag) -> usize {
    let own: HashSet<_> = a.words.iter().collect();
    let other: HashSet<_> = b.words.iter().collect();
    own.intersection(&other).count()
}

fn is_relic(game: &Game, armor: &Armor) -> bool {
    let name = game.home(armor.id).map(|home| home.name.to_lowercase());
    let code = name.as_deref().and_then(|name| name.strip_prefix("cc"));
    code.is_some_and(|code| RELICS.iter().any(|relic| code.starts_with(relic)))
}

/// If this is something to wear, and not a body or a tool of some mod.
pub fn is_clothes(game: &Game, armor: &Armor) -> bool {
    !is_no_clothes(&armor.name, &armor.editor_id, &game.all_meshes(armor))
}

/// If there is something to wear in an outfit, and also for the body if it has something there.
pub fn is_for_people(game: &Game, outfit: &Outfit) -> bool {
    let is_one = |armor: &Armor| game.can_have(armor.id) && is_clothes(game, armor);
    let bodies = bodies(game, outfit);
    let has_clothes = armors(game, outfit).any(is_one);
    let has_gear = || outfit.items.iter().any(|id| game.armor(*id).is_none());
    !is_not_real(&outfit.editor_id)
        && (has_clothes || has_gear())
        && (bodies.is_empty() || bodies.into_iter().any(is_one))
}

/// The races of all people, not of animals.
fn people(game: &Game) -> BTreeSet<Id> {
    let is_person = |keywords: &[Id]| {
        let mut names = keywords.iter().filter_map(|id| game.other(*id));
        names.any(|word| word.editor_id.eq_ignore_ascii_case("ActorTypeNPC"))
    };
    let mut known: HashMap<Id, bool> = HashMap::new();
    let people = game.adults().filter_map(|npc| {
        let race = npc.race?;
        let of_race = || {
            game.race(race)
                .is_some_and(|race| is_person(&race.keywords))
        };
        let is_one = *known.entry(race).or_insert_with(of_race) || is_person(&npc.keywords);
        is_one.then_some(race)
    });
    people.collect()
}

/// People with a name of their own, for clothes such as "Rosa's Dress".
struct Named(HashMap<String, Option<Id>>);

impl Named {
    fn new(game: &Game) -> Self {
        /// "General's Coat" is not only for one of them.
        const TITLES: [&str; 14] = [
            "captain",
            "commander",
            "general",
            "legate",
            "lord",
            "lady",
            "jarl",
            "king",
            "queen",
            "old",
            "high",
            "elder",
            "brother",
            "sister",
        ];
        let mut all: HashMap<String, Option<Id>> = HashMap::new();
        let mut people: Vec<_> = game.adults().filter(|npc| npc.unique).collect();
        people.sort_by_key(|npc| npc.id);
        let mut seen = HashSet::new();
        for npc in people {
            let name = npc.name.to_lowercase();
            // Several records of one person have the same name.
            if name.is_empty() || !seen.insert(name.clone()) {
                continue;
            }
            let first = name.split(' ').next().unwrap_or_default().to_string();
            let is_title = TITLES.contains(&&*first) || owner_of(&words(&first), true).is_some();
            if first != name && !is_title {
                // Two people with this name.
                let known = all.entry(first).or_insert(Some(npc.id));
                *known = known.filter(|id| *id == npc.id);
            }
            all.insert(name, Some(npc.id));
        }
        Self(all)
    }

    fn of(&self, name: &str) -> Option<Id> {
        let name = name.to_lowercase().replace('\u{2019}', "'");
        let (who, _) = name.split_once("'s ")?;
        *self.0.get(who)?
    }
}

/// The factions and races of all whom clothes are made for: one of these lists, and all in it.
#[derive(Default)]
pub struct Owners(Vec<Vec<Vec<Id>>>);

impl Owners {
    fn new(game: &Game) -> Self {
        let factions: HashMap<_, _> = game
            .factions()
            .map(|one| (one.editor_id.to_lowercase(), one.id))
            .collect();
        let races: BTreeSet<_> = game.adults().filter_map(|npc| npc.race).collect();
        let races: Vec<_> = races.iter().filter_map(|id| game.race(*id)).collect();
        let forms = OWNERS.iter().map(|owner| {
            let own = owner.factions.iter().filter_map(|names| {
                let names = names.split('+');
                let all = names.map(|name| factions.get(&name.to_lowercase()).copied());
                all.collect::<Option<Vec<_>>>()
            });
            let is_one = |name: &str| {
                let name = name.to_lowercase();
                owner.races.iter().any(|race| {
                    let race = race.to_lowercase();
                    match race.strip_suffix('*') {
                        Some(start) => name.starts_with(start),
                        None => name == race,
                    }
                })
            };
            let races = races.iter().filter(|race| is_one(&race.editor_id));
            own.chain(races.map(|race| vec![race.id])).collect()
        });
        Self(forms.collect())
    }

    /// If they are in this game at all.
    pub fn are_there(&self, at: usize) -> bool {
        !self.0[at].is_empty()
    }

    fn fits(&self, at: usize, person: &Person) -> bool {
        let is_all = |ids: &Vec<Id>| all(ids.iter().map(|id| person.belongs_to(*id)));
        any(self.0[at].iter().map(is_all)) == Some(true)
    }

    /// The guards of a hold are in one of the armies as well, but wear what their hold has.
    pub fn has(&self, owner: For, person: &Person) -> bool {
        match owner {
            For::Some(at) => {
                let mut others = (0..at).filter(|_| OWNERS[at].is_army());
                self.fits(at, person)
                    && !others.any(|one| OWNERS[one].uniform && self.fits(one, person))
            }
            For::One(id) => person.npc.id == id,
            For::Nobody | For::Creatures => false,
        }
    }
}

/// If this one has no human shape, such as a hagraven, also if a mod makes it look like a woman.
pub fn is_creature(game: &Game, person: &Person) -> bool {
    let mut races = person.races(game).into_iter();
    races.any(|race| is_for_creatures(&words(&race.editor_id)))
}

/// All that the game may pick for the body in an outfit.
pub fn bodies<'a>(game: &'a Game, outfit: &Outfit) -> Vec<&'a Armor> {
    let armors = armors(game, outfit);
    armors.filter(|armor| armor.slots & BODY != 0).collect()
}

/// The same for an outfit or a single piece.
pub fn on_body(game: &Game, id: Id) -> Vec<&Armor> {
    match game.outfit(id) {
        Some(outfit) => bodies(game, outfit),
        None => game.armor(id).into_iter().collect(),
    }
}

/// The price or the quality from which on most of these are, so that one odd record does not
/// matter. Nothing reaches it if there are none.
fn low(mut values: Vec<u32>) -> u32 {
    values.retain(|value| *value > 0);
    values.sort_unstable();
    values.get(values.len() / 4).copied().unwrap_or(u32::MAX)
}

fn labels(game: &Game) -> HashMap<Id, Label> {
    let label = |name: &str| match name {
        "clothingrich" => Some(Label::Rich),
        "clothingpoor" => Some(Label::Poor),
        "armorclothing" | "clothingbody" | "clothinghands" | "clothingfeet" | "clothinghead"
        | "vendoritemclothing" => Some(Label::Cloth),
        // Nobody can sell what is for a quest.
        "daedricartifact" | "vendornosale" => Some(Label::Treasure),
        _ if name.contains("material") && STRONG.iter().any(|one| name.contains(one)) => {
            Some(Label::Strong)
        }
        _ => None,
    };
    let keywords = game.keywords();
    let labels = keywords.map(|word| Some((word.id, label(&word.editor_id.to_lowercase())?)));
    labels.flatten().collect()
}

fn add(unsure: &mut Unsure, plugin: &str, why: &'static str, thing: Id) {
    let unsure = unsure.entry(plugin.to_string()).or_default();
    unsure.entry(why).or_default().push(thing);
}

pub fn name_of(npc: &Npc) -> &str {
    match npc.name.is_empty() {
        true => &npc.editor_id,
        false => &npc.name,
    }
}

fn of_one(game: &Game) -> HashMap<Id, Id> {
    let mut wearers: HashMap<Id, Option<&Npc>> = HashMap::new();
    for npc in game.adults() {
        let outfit = npc.outfit.and_then(|id| game.outfit(id));
        let worn = outfit.iter().flat_map(|outfit| armors(game, outfit));
        // Many followers carry their clothes and have no outfit.
        let carried = npc.carries.iter().filter_map(|id| game.armor(*id));
        for armor in worn.chain(carried) {
            let one = wearers.entry(armor.id).or_insert(Some(npc));
            *one = one.filter(|one| name_of(one) == name_of(npc));
        }
    }
    let home = |id| game.home(id).map(|home| &home.name);
    let is_theirs = |(armor, npc): (Id, Option<&Npc>)| {
        let npc = npc.filter(|npc| npc.unique && home(npc.id) == home(armor))?;
        let is_new = !OF_THE_GAME
            .iter()
            .any(|own| home(armor).is_some_and(|one| same(own, one)));
        is_new.then_some((armor, npc.id))
    };
    wearers.into_iter().filter_map(is_theirs).collect()
}

/// The pieces for the body that people with different names wear.
fn shared(game: &Game) -> HashSet<Id> {
    let mut names: HashMap<Id, &str> = HashMap::new();
    let mut shared = HashSet::new();
    for npc in game.adults() {
        let name = name_of(npc);
        let outfit = npc.outfit.and_then(|id| game.outfit(id));
        for armor in outfit.iter().flat_map(|outfit| bodies(game, outfit)) {
            if *names.entry(armor.id).or_insert(name) != name {
                shared.insert(armor.id);
            }
        }
    }
    shared
}

/// What at least three people with different names wear, by its meshes. Of those that look the
/// same it is the one without magic that most wear, and not what only a hero has.
fn common(game: &Game) -> HashMap<Vec<Id>, Id> {
    let mut wearers: HashMap<Id, BTreeSet<&str>> = HashMap::new();
    // Falmer and the dead in tombs wear armor too.
    let races = people(game);
    let is_person = |npc: &&Npc| npc.race.is_some_and(|race| races.contains(&race));
    for npc in game.adults().filter(is_person) {
        if let Some(outfit) = npc.outfit {
            wearers.entry(outfit).or_default().insert(name_of(npc));
        }
    }
    let mut names: HashMap<Id, BTreeSet<&str>> = HashMap::new();
    for (outfit, own) in &wearers {
        let outfit = game.outfit(*outfit);
        for armor in outfit.iter().flat_map(|outfit| armors(game, outfit)) {
            names.entry(armor.id).or_default().extend(own);
        }
    }
    let many = names.into_iter().filter(|(_, names)| names.len() > 2);
    let many = many.filter_map(|(id, names)| Some((game.armor(id)?, names.len())));
    // Without a mesh nobody knows what looks the same.
    let mut many: Vec<_> = many.filter(|(a, _)| !a.addons.is_empty()).collect();
    many.sort_by_key(|(armor, names)| (!armor.enchanted, *names, Reverse(armor.id)));
    let all = many.into_iter();
    // The last one stays.
    all.map(|(armor, _)| (armor.addons.clone(), armor.id))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_odd_value_does_not_move_the_line() {
        assert_eq!(low(vec![100, 0, 1, 90, 80, 85, 95, 120]), 80);
        assert_eq!(low(vec![0]), u32::MAX);
    }
}
