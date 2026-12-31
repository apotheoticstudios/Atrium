//! Who sells what, and from which chest. Only read if somebody asks, because the chests stand in
//! cells, which are most of a plugin.
use crate::file::{self, Kind, fields, u32_at};
use crate::{Data, Game, Id, NOWHERE};
use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::File;
use std::io;

/// A faction of merchants.
#[derive(Clone, Debug, PartialEq)]
pub struct Shop {
    pub faction: Id,
    /// What its goods are in. This is the kind of chest, not the one that stands in the world.
    pub chest: Id,
    /// The keywords of what it buys and sells, or of what it does not.
    pub list: Vec<Id>,
    all_but: bool,
}

impl Shop {
    /// If it has things with these keywords. The game does not show others, even if they are there.
    pub fn sells(&self, keywords: &[Id]) -> bool {
        self.list.iter().any(|id| keywords.contains(id)) != self.all_but
    }
}

const MERCHANTS: u32 = 0x4000;

impl Game {
    /// All shops with a chest, by its ID. Several factions can share one.
    ///
    /// shortcut: a later plugin that puts another kind of chest in the same place does not count.
    /// Read all plugins for that if such a mod turns up.
    pub fn shops(&self, data: &Data) -> io::Result<BTreeMap<Id, Vec<Shop>>> {
        let (mut factions, mut lists) = (BTreeMap::new(), HashMap::new());
        let open = |name: &str| -> io::Result<Option<File>> {
            let Some(path) = data.find(name) else {
                return Ok(None);
            };
            let mut file = File::open(path)?;
            Ok(file::header(&mut file)?.map(|_| file))
        };
        for (index, plugin) in self.plugins.iter().enumerate() {
            let Some(mut file) = open(&plugin.name)?.filter(|_| !plugin.broken) else {
                continue;
            };
            let resolve = self.resolve(index);
            let is_wanted = |kind: Kind| [*b"FACT", *b"FLST"].contains(&kind);
            let (groups, _) = file::groups(&mut file, is_wanted)?;
            for raw in groups
                .iter()
                .filter_map(|group| file::records(group))
                .flatten()
            {
                let id = resolve(raw.id);
                let data = match raw.compressed {
                    true => file::unpack(raw.data).map(Cow::Owned),
                    false => Some(Cow::Borrowed(raw.data)),
                };
                let data = data.filter(|_| !raw.deleted).unwrap_or_default();
                let fields = fields(&data).unwrap_or_default();
                let one = |kind: Kind| fields.iter().find(|field| field.0 == kind).map(|f| f.1);
                let link = |kind| u32_at(one(kind)?, 0).filter(|raw| *raw != 0).map(&resolve);
                if &raw.kind == b"FLST" {
                    let items = fields.iter().filter(|field| &field.0 == b"LNAM");
                    let items = items.filter_map(|field| Some(resolve(u32_at(field.1, 0)?)));
                    lists.insert(id, items.collect::<Vec<_>>());
                    continue;
                }
                let flags = one(*b"DATA").and_then(|data| u32_at(data, 0)).unwrap_or(0);
                let all_but =
                    one(*b"VENV").is_some_and(|data| data.get(9).is_some_and(|b| *b != 0));
                let shop = link(*b"VENC").filter(|_| flags & MERCHANTS != 0);
                match shop {
                    Some(chest) => factions.insert(id, (chest, link(*b"VEND"), all_but)),
                    None => factions.remove(&id),
                };
            }
        }
        let mut kinds: HashMap<Id, Id> = HashMap::new();
        for (index, plugin) in self.plugins.iter().enumerate() {
            let chests = factions.values().map(|(chest, ..)| *chest);
            let chests: HashSet<_> = chests.filter(|id| plugin.owns(*id)).collect();
            let file = match chests.is_empty() || plugin.broken {
                true => None,
                false => open(&plugin.name)?,
            };
            let Some(file) = file else {
                continue;
            };
            let resolve = self.resolve(index);
            let is_one = |raw| chests.contains(&resolve(raw));
            for (id, data) in file::placed(file, chests.len(), is_one)? {
                let fields = fields(&data).unwrap_or_default();
                let name = fields.iter().find(|field| &field.0 == b"NAME");
                kinds.extend(
                    name.and_then(|field| Some((resolve(id), resolve(u32_at(field.1, 0)?)))),
                );
            }
        }
        let mut shops: BTreeMap<Id, Vec<Shop>> = BTreeMap::new();
        for (faction, (chest, list, all_but)) in factions {
            let Some(chest) = kinds.get(&chest).filter(|id| **id != NOWHERE) else {
                continue;
            };
            let list = list.and_then(|list| lists.get(&list)).cloned();
            shops.entry(*chest).or_default().push(Shop {
                faction,
                chest: *chest,
                list: list.unwrap_or_default(),
                all_but,
            });
        }
        Ok(shops)
    }
}
