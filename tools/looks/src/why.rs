//! Why somebody gets a look, or gets none.
use crate::list::{From, List, Look, Painted, Shapes};
use crate::rules::{Kept, Rules, Sex, Source, Who, sex};
use crate::skins::Skin;
use atrium_plugins::{Game, Part};
use serde::Serialize;
use shared::person::can_follow;
use shared::tags::Tags;

/// What an adult gets, for a page. Without a shape, a skin or a paint it is nothing of these.
#[derive(Serialize)]
pub struct PersonGets {
    /// As in the list of those who never change.
    id: String,
    /// Of the same person, for the battle and so on.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    other_records: Vec<String>,
    name: String,
    /// Nothing if the game decides it.
    woman: Option<bool>,
    /// The first of the groups that a page offers.
    #[serde(skip_serializing_if = "Option::is_none")]
    group: Option<&'static str>,
    /// The one that goes by race.
    #[serde(skip_serializing_if = "Option::is_none")]
    race: Option<&'static str>,
    /// They can follow the player.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    follows: bool,
    /// What they are, such as `cook`, the work first. NPC clothing also says why.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    tags: Vec<&'static str>,
    /// From 0 for somebody slim to 100 for somebody heavy. If the game picks one of several, it is that of one of them.
    weight: u8,
    shape: Option<String>,
    /// One of them, if the game chooses, as often as in the game.
    #[serde(skip_serializing_if = "Option::is_none")]
    example: Option<String>,
    skin: Option<String>,
    /// With the chance, where it is not decided yet.
    paints: Vec<String>,
    /// From where the shape is, or why there is none.
    shape_by: String,
    skin_by: String,
    /// `again` in the rules gives them another one.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    is_rolled: bool,
}

pub struct Known<'a> {
    pub game: &'a Game,
    pub rules: &'a Rules,
    pub shapes: &'a Shapes,
    pub skins: &'a [Skin],
    /// By what they do, and by their race.
    pub groups: &'a [Vec<(&'static str, Who)>; 2],
}

impl Known<'_> {
    pub fn person(&self, look: &Look) -> PersonGets {
        let npc = look.npc;
        let known = [npc.name.trim(), &npc.editor_id];
        let known = known.into_iter().find(|name| !name.is_empty());
        let (found, from) = &look.shape;
        let sex = sex(self.game, npc);
        let of_sex = &self.shapes[usize::from(sex == Some(Sex::Male))];
        let shapes: Vec<_> = found.iter().map(|at| &*of_sex[*at].0).collect();
        let shape_by = self.by(*from, "OBody NG", &shapes) + each_time(&shapes);
        let (found, from) = &look.skin;
        let skins: Vec<_> = found.iter().map(|at| &*self.skins[*at].name).collect();
        let skin_by = self.by(*from, "OSkin NG", &[]) + each_time(&skins);
        let paint = |paint: &Painted| {
            let names: Vec<_> = paint.names.iter().map(String::as_str).collect();
            let (names, by) = (one_of(&names)?, self.by(From::Rule(paint.rule), "", &[]));
            let chance = self.rules.rules[paint.rule].chance;
            Some(if paint.sure {
                format!("{names}, {by}")
            } else {
                format!("{names}, {by}, for {chance} of 100")
            })
        };
        let [group, race] = self.groups.each_ref().map(|groups| {
            let mut all = groups.iter();
            all.find(|(_, who)| who.fits(self.game, npc))
                .map(|(name, _)| *name)
        });
        let others = look.records.iter().filter(|id| **id != npc.id);
        PersonGets {
            id: self.game.text_id(npc.id),
            other_records: others.map(|id| self.game.text_id(*id)).collect(),
            name: known.unwrap_or("Without a name").into(),
            woman: sex.map(|sex| sex == Sex::Female),
            group,
            race,
            follows: can_follow(&self.game.sources(npc, Part::Factions)) == Some(true),
            tags: {
                let tags = self.rules.tags.get(&npc.id).into_iter().flat_map(Tags::all);
                tags.map(|tag| tag.id).collect()
            },
            weight: {
                let all = self.game.sources(npc, Part::Traits);
                let weight = all.first().map_or(100., |npc| npc.weight);
                weight.clamp(0., 100.).round() as u8
            },
            shape: one_of(&shapes),
            example: look.example.map(|at| of_sex[at].0.to_string()),
            skin: one_of(&skins),
            paints: look.paints.iter().filter_map(paint).collect(),
            shape_by,
            skin_by,
            is_rolled: look.is_rolled,
        }
    }

    fn by(&self, from: From, settings: &str, shapes: &[&str]) -> String {
        match from {
            From::Rule(at) => {
                let rule = &self.rules.rules[at];
                match rule.source {
                    Source::User => format!("by the rule \"{}\"", rule.name),
                    // "Made for Orcs"
                    Source::MadeFor => rule.name.replacen('M', "m", 1),
                    Source::General => {
                        let more = rule.splits[0].more(shapes);
                        let more = more.map(|kinds| format!(", more often {kinds}"));
                        format!("by chance, from General{}", more.unwrap_or_default())
                    }
                }
            }
            From::Others => format!("by the settings for {settings}"),
            From::BodyGen => "from another mod, through RaceMenu".into(),
            From::Keyword => "a mod asks for that".into(),
            From::Kept(Kept::Never) => "you chose that this person never changes".into(),
            From::Kept(Kept::Rule(at)) => {
                let name = &self.rules.rules[at].name;
                format!("you chose that \"{name}\" stay as they are")
            }
            From::Kept(Kept::Ube) => "nothing here is made for the body UBE".into(),
            From::Kept(Kept::Follower) => "can follow you, and followers are left out".into(),
            From::Kept(Kept::Body) => "they have a body of their own".into(),
            From::Kept(Kept::Being) => {
                "is not like other people, and keeps theirs unless you choose something".into()
            }
            From::Old => "old people keep theirs, unless you choose something else".into(),
            From::Nobody => "no rule that fits has one".into(),
        }
    }

    /// `name` is an ID, an EditorID, or the name that the game shows. Many can have the same one.
    pub fn why(&self, list: &List, name: &str) -> Result<Vec<PersonGets>, String> {
        let is_one = |look: &&Look| {
            let npc = look.npc;
            let names = [&npc.name, &npc.editor_id, &self.game.text_id(npc.id)];
            names
                .iter()
                .any(|known| known.to_lowercase() == name.to_lowercase())
        };
        let all = list.looks.iter().filter(is_one);
        let all: Vec<_> = all.map(|look| self.person(look)).collect();
        if all.is_empty() {
            return Err(format!(
                "No person who is surely an adult has the name {name}."
            ));
        }
        Ok(all)
    }
}

impl PersonGets {
    pub fn text(&self) -> String {
        let or_none = |look: &Option<String>| look.clone().unwrap_or_else(|| "none".into());
        let mut text = format!("{}, {}\n", self.name, self.id);
        text += &format!("  Shape: {}, {}\n", or_none(&self.shape), self.shape_by);
        text += &format!("  Skin: {}, {}\n", or_none(&self.skin), self.skin_by);
        if self.skin.is_some() {
            text += "    Whoever has a skin of their own from a mod keeps it\n";
        }
        for paint in &self.paints {
            text += &format!("  Tattoo: {paint}\n");
        }
        text
    }
}

/// Why there are several: only the game knows how many there are of a guard, or who a bandit is.
fn each_time(names: &[&str]) -> &'static str {
    if names.len() > 1 {
        ", and the game chooses for each of them"
    } else {
        ""
    }
}

fn one_of(names: &[&str]) -> Option<String> {
    match names {
        [] => None,
        [name] => Some(name.to_string()),
        names => Some(format!("one of {}", some(names))),
    }
}

/// The first five.
pub fn some(names: &[impl AsRef<str>]) -> String {
    let first: Vec<_> = names.iter().take(5).map(|name| name.as_ref()).collect();
    let first = first.join(", ");
    match names.len().saturating_sub(5) {
        0 => first,
        more => format!("{first} and {more} more"),
    }
}
