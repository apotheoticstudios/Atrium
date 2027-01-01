//! What a record says. Only the fields that the tools need.
use crate::file::{Kind, f32_at, fields, text, u16_at, u32_at};
use crate::strings::Strings;
use crate::{Id, Part};

pub const KINDS: [Kind; 17] = [
    *b"NPC_", *b"RACE", *b"LVLN", *b"OTFT", *b"ARMO", *b"ARMA", *b"FACT", *b"KYWD", *b"VTYP",
    *b"CLAS", *b"WEAP", *b"LVLI", *b"TXST", *b"PACK", *b"LCTN", *b"RELA", *b"ASTP",
];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Npc {
    pub id: Id,
    pub editor_id: String,
    /// Empty if the file with the translations is not there.
    pub name: String,
    pub female: bool,
    pub unique: bool,
    /// Only a face for the menu that makes characters.
    pub preset: bool,
    pub race: Option<Id>,
    pub height: f32,
    /// From 0 for somebody slim to 100 for somebody heavy.
    pub weight: f32,
    pub voice: Option<Id>,
    pub class: Option<Id>,
    pub skin: Option<Id>,
    pub outfit: Option<Id>,
    /// Things and lists of things, besides the outfit.
    pub carries: Vec<Id>,
    /// Those that it is a member of.
    pub factions: Vec<Id>,
    /// Those that it only has a rank below zero in. A script can make it a member.
    pub later_factions: Vec<Id>,
    pub keywords: Vec<Id>,
    /// What it does all day.
    pub packages: Vec<Id>,
    /// An NPC or a list of NPCs that parts of this one come from. See `Game::sources`.
    pub template: Option<Id>,
    pub(crate) from_template: u16,
}

impl Npc {
    /// If this part comes from the template.
    pub fn takes(&self, part: Part) -> bool {
        self.template.is_some() && self.from_template & part as u16 != 0
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Race {
    pub id: Id,
    pub editor_id: String,
    pub name: String,
    pub keywords: Vec<Id>,
    /// Whose armour it wears.
    pub armor_race: Option<Id>,
    pub(crate) child: bool,
    /// Of men and women.
    pub(crate) heights: [f32; 2],
    pub(crate) morph_race: Option<Id>,
    pub(crate) skin: Option<Id>,
    pub(crate) voices: Vec<Id>,
    pub(crate) skeletons: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Outfit {
    pub id: Id,
    pub editor_id: String,
    /// Armour, or lists of items.
    pub items: Vec<Id>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Armor {
    pub id: Id,
    pub editor_id: String,
    pub name: String,
    /// One bit for each slot, from 30 on.
    pub slots: u32,
    pub keywords: Vec<Id>,
    pub enchanted: bool,
    /// 0 is light armour, 1 heavy, and 2 clothes and jewellery.
    pub weight: u32,
    pub price: u32,
    /// How well it protects, a hundred times what the game shows.
    pub rating: u32,
    /// The meshes, each for some races. Two pieces with the same ones look the same.
    pub addons: Vec<Id>,
}

/// A town, a house, a cave and so on. Each is in a larger one.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Place {
    pub id: Id,
    pub editor_id: String,
    pub keywords: Vec<Id>,
    pub parent: Option<Id>,
    /// The NPCs that stand in it at the start, with the smallest place in it where each of them is.
    pub(crate) people: Vec<(Id, Id)>,
}

/// What two NPCs are to each other, such as a parent and a child.
#[derive(Debug)]
pub struct Relation {
    pub both: [Id; 2],
    pub kind: Option<Id>,
}

/// A faction, keyword, voice, class, package, kind of relation or weapon.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Other {
    pub kind: Kind,
    pub id: Id,
    pub editor_id: String,
    pub name: String,
    /// How a weapon is held: 7 is a bow, 9 a crossbow.
    pub held: u8,
}

/// The game picks some of these, or takes all of them.
#[derive(Debug)]
pub struct List {
    pub editor_id: String,
    pub entries: Vec<Id>,
    pub gives_all: bool,
}

/// The meshes of a piece for some races.
#[derive(Debug)]
pub struct Addon {
    pub races: Vec<Id>,
    /// What men and what women wear, as it is written in the plugin. Empty if there is none.
    pub meshes: [String; 2],
    /// Parts of each mesh by name, and the records with other textures for them.
    pub(crate) recoloured: [Vec<(String, Id)>; 2],
    /// A mod has a mesh of its own for women, and for men only one that is in the game anyway.
    pub(crate) borrows: bool,
}

impl Addon {
    /// The mesh and its other textures. For women those for men, if there are no others.
    pub(crate) fn of(&self, female: bool) -> (&str, &[(String, Id)]) {
        let at = usize::from(female && !self.meshes[1].is_empty());
        (&self.meshes[at], &self.recoloured[at])
    }
}

#[derive(Debug)]
pub enum Record {
    Npc(Npc),
    Race(Race),
    NpcList(List),
    ItemList(List),
    Outfit(Outfit),
    Armor(Armor),
    Addon(Addon),
    /// The first file of a set of textures, which has the colours.
    Texture(String),
    Place(Place),
    Relation(Relation),
    Other(Other),
}

/// `None` if the record is broken. With `strings`, names are only numbers. `resolve` makes the ID of the game from that of the file.
pub fn record(
    kind: Kind,
    id: Id,
    data: &[u8],
    strings: Option<&Strings>,
    resolve: impl Fn(u32) -> Id,
) -> Option<Record> {
    let fields = fields(data)?;
    let all = |kind: Kind| fields.iter().filter(move |f| f.0 == kind).map(|f| f.1);
    let one = |kind| all(kind).next();
    let id_at = |data: &[u8], at| u32_at(data, at).filter(|raw| *raw != 0).map(&resolve);
    let link = |kind| one(kind).and_then(|data| id_at(data, 0));
    let links = |kind| -> Vec<Id> {
        let each = all(kind).flat_map(|data| data.chunks(4));
        each.filter_map(|raw| id_at(raw, 0)).collect()
    };
    let editor_id = one(*b"EDID").map(text).unwrap_or_default();
    let name = one(*b"FULL").map(|data| match strings {
        Some(strings) => strings.get(data),
        None => text(data),
    });
    // Some begin with a space to be the first in a list, and some are nothing else.
    let name = name.unwrap_or_default().trim().to_owned();
    Some(match &kind {
        b"NPC_" => {
            let base = one(*b"ACBS")?;
            let flags = u32_at(base, 0)?;
            let (mut factions, mut later_factions) = (Vec::new(), Vec::new());
            for data in all(*b"SNAM") {
                let member = data.get(4).is_none_or(|rank| rank.cast_signed() >= 0);
                let list = if member {
                    &mut factions
                } else {
                    &mut later_factions
                };
                list.extend(id_at(data, 0));
            }
            Record::Npc(Npc {
                id,
                editor_id,
                name,
                female: flags & 0x1 != 0,
                preset: flags & 0x4 != 0,
                unique: flags & 0x20 != 0,
                race: link(*b"RNAM"),
                height: one(*b"NAM6").map_or(Some(1.0), |data| f32_at(data, 0))?,
                weight: one(*b"NAM7").map_or(Some(100.0), |data| f32_at(data, 0))?,
                voice: link(*b"VTCK"),
                class: link(*b"CNAM"),
                skin: link(*b"WNAM"),
                outfit: link(*b"DOFT"),
                carries: all(*b"CNTO").filter_map(|data| id_at(data, 0)).collect(),
                factions,
                later_factions,
                keywords: links(*b"KWDA"),
                packages: links(*b"PKID"),
                template: link(*b"TPLT"),
                from_template: u16_at(base, 18)?,
            })
        }
        b"RACE" => {
            let data = one(*b"DATA")?;
            Record::Race(Race {
                id,
                editor_id,
                name,
                keywords: links(*b"KWDA"),
                armor_race: link(*b"RNAM"),
                child: u32_at(data, 32)? & 0x4 != 0,
                heights: [f32_at(data, 16)?, f32_at(data, 20)?],
                morph_race: link(*b"NAM8"),
                skin: link(*b"WNAM"),
                voices: links(*b"VTCK"),
                skeletons: all(*b"ANAM").map(text).collect(),
            })
        }
        b"LVLN" | b"LVLI" => {
            let entries = all(*b"LVLO").filter_map(|data| id_at(data, 4)).collect();
            let first = |name| one(name).and_then(|data| data.first().copied());
            // Neither by chance nor only from some level on.
            let gives_all = first(*b"LVLF").is_some_and(|flags| flags & 0x4 != 0)
                && first(*b"LVLD").is_none_or(|none| none == 0)
                && all(*b"LVLO").all(|data| matches!(data, [0 | 1, 0, ..]));
            let list = List {
                editor_id,
                entries,
                gives_all,
            };
            if &kind == b"LVLN" {
                Record::NpcList(list)
            } else {
                Record::ItemList(list)
            }
        }
        b"OTFT" => Record::Outfit(Outfit {
            id,
            editor_id,
            items: links(*b"INAM"),
        }),
        b"ARMO" => Record::Armor(Armor {
            id,
            editor_id,
            name,
            slots: one(*b"BOD2")
                .or(one(*b"BODT"))
                .and_then(|data| u32_at(data, 0))
                .unwrap_or(0),
            keywords: links(*b"KWDA"),
            enchanted: link(*b"EITM").is_some(),
            // The old kind of field has something else in between.
            weight: one(*b"BOD2")
                .and_then(|data| u32_at(data, 4))
                .or(one(*b"BODT").and_then(|data| u32_at(data, 8)))
                .unwrap_or(2),
            price: one(*b"DATA").and_then(|data| u32_at(data, 0)).unwrap_or(0),
            rating: one(*b"DNAM").and_then(|data| u32_at(data, 0)).unwrap_or(0),
            addons: links(*b"MODL"),
        }),
        b"ARMA" => {
            let mut races = links(*b"MODL");
            races.extend(link(*b"RNAM"));
            let mesh = |kind| one(kind).map(text).unwrap_or_default();
            let meshes = [mesh(*b"MOD2"), mesh(*b"MOD3")];
            let recoloured = |kind| -> Vec<(String, Id)> {
                let data = one(kind).unwrap_or_default();
                let count = u32_at(data, 0).unwrap_or(0);
                let mut at = 4;
                let mut next = || {
                    let size = usize::try_from(u32_at(data, at)?).ok()?;
                    let name = data.get(at + 4..)?.get(..size)?;
                    let set = id_at(data, at + 4 + size)?;
                    // After it comes the number of the part.
                    at += 4 + size + 8;
                    Some((text(name).to_lowercase(), set))
                };
                (0..count).map_while(|_| next()).collect()
            };
            Record::Addon(Addon {
                races,
                meshes,
                recoloured: [recoloured(*b"MO2S"), recoloured(*b"MO3S")],
                // `Game::look_who_borrows` says it.
                borrows: false,
            })
        }
        b"LCTN" => {
            // A plugin that changes a place of another one only says whom it adds.
            let people = all(*b"LCUN").chain(all(*b"ACUN"));
            let people = people.flat_map(|data| data.chunks(12));
            let people = people.filter_map(|one| Some((id_at(one, 0)?, id_at(one, 8)?)));
            Record::Place(Place {
                id,
                editor_id,
                keywords: links(*b"KWDA"),
                parent: link(*b"PNAM"),
                people: people.collect(),
            })
        }
        b"RELA" => {
            let data = one(*b"DATA")?;
            Record::Relation(Relation {
                both: [id_at(data, 0)?, id_at(data, 4)?],
                kind: id_at(data, 12),
            })
        }
        b"TXST" => Record::Texture(one(*b"TX00").map(text).unwrap_or_default()),
        _ => Record::Other(Other {
            kind,
            id,
            editor_id,
            name,
            held: one(*b"DNAM").map_or(0, |data| *data.first().unwrap_or(&0)),
        }),
    })
}
