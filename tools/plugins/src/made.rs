//! A small plugin of our own, which only has outfits. It changes no record of others.
use crate::{Game, Id, Plugin, Record, file, record::Outfit};
use std::collections::{BTreeSet, HashMap, HashSet};

/// The numbers that a light plugin can use in all versions of the game.
const NUMBERS: std::ops::RangeInclusive<u32> = 0x800..=0xFFF;

/// How many outfits there is room for.
pub const ROOM: usize = 0x800;
/// How many other plugins ours can name. The place in this list is one byte of each ID, and the
/// last numbers mean something else in the game.
const MASTERS: usize = 250;

impl Game {
    /// Puts outfits with these pieces into the game, as if this plugin of ours had them and nothing
    /// else. One that it has already keeps its ID, because that stands in the save.
    /// There is only `ROOM` for so many, and
    /// their pieces can come from 250 plugins. Returns how many more there were.
    pub fn make_outfits(&mut self, plugin: &str, wanted: &BTreeSet<Vec<Id>>) -> usize {
        let index = self
            .plugins
            .iter()
            .position(|p| p.name.eq_ignore_ascii_case(plugin));
        let index = index.unwrap_or(self.plugins.len());
        let new = || {
            let light = self.plugins.iter().filter(|p| p.light).count();
            (true, 0xFE00_0000 | (light as u32) << 12)
        };
        let (light, start) = self
            .plugins
            .get(index)
            .map_or_else(new, |p| (p.light, p.start));
        let own = Plugin {
            name: plugin.into(),
            light,
            start,
            ..Plugin::default()
        };
        let old = self.records.extract_if(|id, _| own.owns(*id));
        let old = old.filter_map(|(id, record)| match record {
            Some(Record::Outfit(outfit)) => Some((outfit.items, id)),
            _ => None,
        });
        let old: HashMap<_, _> = old.collect();
        let used: HashSet<_> = old.values().copied().collect();
        // Those of outfits that are gone come last.
        let numbers = NUMBERS.map(|number| Id(start | number));
        let (gone, free): (Vec<_>, Vec<_>) = numbers.partition(|id| used.contains(id));
        let kept: HashSet<_> = wanted.iter().filter_map(|items| old.get(items)).collect();
        let gone = gone.into_iter().filter(|id| !kept.contains(id));
        let mut free = free.into_iter().chain(gone);
        let mut left_out = 0;
        let mut homes = BTreeSet::new();
        for items in wanted {
            let new = items.iter().filter_map(|id| Some(self.home(*id)?.start));
            let new: BTreeSet<_> = new.filter(|start| !homes.contains(start)).collect();
            if homes.len() + new.len() > MASTERS {
                left_out += 1;
                continue;
            }
            homes.extend(new);
            let Some(id) = old.get(items).copied().or_else(|| free.next()) else {
                left_out += 1;
                continue;
            };
            let outfit = Outfit {
                id,
                editor_id: format!("AtriumOutfit{:X}", id.0 & own.mask()),
                items: items.clone(),
            };
            self.records.insert(id, Some(Record::Outfit(outfit)));
        }
        self.homes.insert(start, index);
        match self.plugins.get_mut(index) {
            Some(plugin) => *plugin = own,
            None => self.plugins.push(own),
        }
        left_out
    }

    /// The file of a light plugin with these outfits, and the plugins that it needs.
    pub fn plugin_with(&self, outfits: &BTreeSet<Id>) -> (Vec<u8>, Vec<&str>) {
        let outfits: Vec<_> = outfits.iter().filter_map(|id| self.outfit(*id)).collect();
        let items = || outfits.iter().flat_map(|outfit| &outfit.items);
        let home = |id: &Id| self.home(*id).map(|home| home.start);
        let homes: HashSet<_> = items().filter_map(home).collect();
        let masters = self.plugins.iter().filter(|p| homes.contains(&p.start));
        let masters: Vec<_> = masters.collect();
        // In the file an ID starts with the place of its plugin in the list of masters.
        let raw = |id: &Id| {
            let place = masters.iter().position(|master| master.owns(*id));
            let place = place.unwrap_or(masters.len()) as u32;
            let mask = self.home(*id).map_or(0, Plugin::mask);
            (place << 24 | id.0 & mask).to_le_bytes()
        };
        let records = outfits.iter().map(|outfit| {
            let items: Vec<_> = outfit.items.iter().flat_map(raw).collect();
            let name = file::zero(&outfit.editor_id);
            let fields = [file::field(b"EDID", &name), file::field(b"INAM", &items)];
            file::record(b"OTFT", 0, raw(&outfit.id), &fields.concat())
        });
        let records = records.collect::<Vec<_>>().concat();

        let next = outfits.iter().map(|outfit| outfit.id.0 & 0xFFF).max();
        let next = next.map_or(0x800, |last| last + 1);
        let count = outfits.len() as u32 + u32::from(!outfits.is_empty());
        let version = 1.7_f32.to_le_bytes();
        let about = [version, count.to_le_bytes(), next.to_le_bytes()].concat();
        let mut head = file::field(b"HEDR", &about);
        head.extend(file::field(b"CNAM", &file::zero("Atrium")));
        let about = "Written by Atrium from your rules. Changes are lost.";
        head.extend(file::field(b"SNAM", &file::zero(about)));
        for master in &masters {
            head.extend(file::field(b"MAST", &file::zero(&master.name)));
            head.extend(file::field(b"DATA", &[0; 8]));
        }
        let mut bytes = file::record(b"TES4", file::LIGHT, [0; 4], &head);
        if !records.is_empty() {
            bytes.extend(file::group(b"OTFT", &records));
        }
        (bytes, masters.iter().map(|m| m.name.as_str()).collect())
    }
}
