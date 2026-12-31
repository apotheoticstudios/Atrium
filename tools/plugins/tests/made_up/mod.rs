//! Writes small plugins for tests. Tests of other tools can use it with
//! `#[path = "../../plugins/tests/made_up/mod.rs"] mod made_up;`.
#![allow(dead_code)]
use atrium_plugins::{Data, Game, Id};
use std::path::PathBuf;
use std::{env, fs, io};

pub const COMPRESSED: u32 = 0x4_0000;
pub const DELETED: u32 = 0x20;
pub const LIGHT: u32 = 0x200;
/// The names are numbers of texts in another file.
pub const LOCALIZED: u32 = 0x80;
pub const MASTER: u32 = 0x1;

/// Flags in the template of an NPC.
pub const TRAITS: u16 = 0x1;
pub const FACTIONS: u16 = 0x4;
pub const INVENTORY: u16 = 0x100;

pub fn field(kind: &str, data: &[u8]) -> Vec<u8> {
    let size = u16::try_from(data.len()).unwrap();
    [kind.as_bytes(), &size.to_le_bytes(), data].concat()
}

pub fn text(kind: &str, text: &str) -> Vec<u8> {
    field(kind, &[text.as_bytes(), b"\0"].concat())
}

pub fn link(kind: &str, id: u32) -> Vec<u8> {
    field(kind, &id.to_le_bytes())
}

pub fn number(kind: &str, number: f32) -> Vec<u8> {
    field(kind, &number.to_le_bytes())
}

/// The base data of an NPC. Bit 0 of `flags` is a woman.
pub fn base(flags: u32, from_template: u16) -> Vec<u8> {
    let mut data = [0; 24];
    data[..4].copy_from_slice(&flags.to_le_bytes());
    data[18..20].copy_from_slice(&from_template.to_le_bytes());
    field("ACBS", &data)
}

pub fn race_data(child: bool, height: f32) -> Vec<u8> {
    let mut data = [0; 128];
    data[16..20].copy_from_slice(&height.to_le_bytes());
    data[20..24].copy_from_slice(&height.to_le_bytes());
    data[32] = if child { 0x4 } else { 0 };
    field("DATA", &data)
}

pub fn head(kind: &str, size: usize, flags: u32, id: u32) -> Vec<u8> {
    let size = u32::try_from(size).unwrap();
    let mut head = kind.as_bytes().to_vec();
    for number in [size, flags, id, 0, 44] {
        head.extend(number.to_le_bytes());
    }
    head
}

/// A plugin. Its own IDs start with the number of its masters.
#[derive(Default)]
pub struct Made {
    flags: u32,
    masters: Vec<String>,
    records: Vec<u8>,
}

impl Made {
    pub fn new(flags: u32, masters: &[&str]) -> Self {
        Self {
            flags,
            masters: masters.iter().map(|m| m.to_string()).collect(),
            records: Vec::new(),
        }
    }

    pub fn flagged(mut self, kind: &str, id: u32, flags: u32, fields: &[Vec<u8>]) -> Self {
        let data = fields.concat();
        let record = [head(kind, data.len(), flags, id), data].concat();
        // One group for each record. The game wants one for each kind, but reading is the same.
        let mut group = head("GRUP", record.len() + 24, 0, 0);
        group[8..12].copy_from_slice(kind.as_bytes());
        self.records.extend([group, record].concat());
        self
    }

    pub fn record(self, kind: &str, id: u32, name: &str, fields: &[Vec<u8>]) -> Self {
        let fields = [&[text("EDID", name)], fields].concat();
        self.flagged(kind, id, 0, &fields)
    }

    pub fn race(self, id: u32, name: &str, child: bool) -> Self {
        self.record("RACE", id, name, &[race_data(child, 1.0)])
    }

    pub fn npc(self, id: u32, name: &str, race: u32, more: &[Vec<u8>]) -> Self {
        let fields = [&[base(0, 0), link("RNAM", race)], more].concat();
        self.record("NPC_", id, name, &fields)
    }

    /// An NPC that takes the given parts from an NPC or a list.
    pub fn from(self, id: u32, name: &str, race: u32, template: u32, parts: u16) -> Self {
        let fields = [base(0, parts), link("RNAM", race), link("TPLT", template)];
        self.record("NPC_", id, name, &fields)
    }

    pub fn list(self, id: u32, name: &str, entries: &[u32]) -> Self {
        let entry = |id: &u32| {
            let data = [&[1, 0, 0, 0][..], &id.to_le_bytes(), &[1, 0, 0, 0]].concat();
            field("LVLO", &data)
        };
        let fields: Vec<_> = entries.iter().map(entry).collect();
        self.record("LVLN", id, name, &fields)
    }

    pub fn bytes(&self) -> Vec<u8> {
        let mut data = field("HEDR", &[0; 12]);
        for master in &self.masters {
            data.extend(text("MAST", master));
            data.extend(field("DATA", &[0; 8]));
        }
        let head = head("TES4", data.len(), self.flags, 0);
        [head, data, self.records.clone()].concat()
    }
}

/// A game folder that goes when the test ends.
pub struct Folder(pub PathBuf);

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl Folder {
    pub fn new(test: &str) -> Self {
        // Cargo gives no folder to tests inside `src`.
        let folder = option_env!("CARGO_TARGET_TMPDIR").map_or_else(env::temp_dir, PathBuf::from);
        // Tests of two packages can run at the same time.
        let folder = Self(folder.join(env!("CARGO_PKG_NAME")).join(test));
        let _ = fs::remove_dir_all(&folder.0);
        fs::create_dir_all(folder.data()).unwrap();
        folder
    }

    pub fn data(&self) -> PathBuf {
        self.0.join("Data")
    }

    pub fn list(&self) -> PathBuf {
        self.0.join("plugins.txt")
    }

    /// Writes plugins and makes them active in this order.
    pub fn plugins(&self, plugins: &[(&str, Vec<u8>)]) {
        let mut list = "# made by a test\r\n".to_string();
        for (name, bytes) in plugins {
            fs::write(self.data().join(name), bytes).unwrap();
            list += &format!("*{name}\r\n");
        }
        fs::write(self.list(), list).unwrap();
    }

    pub fn game(&self) -> io::Result<Game> {
        Game::read(&Data::new(self.data()), &self.list())
    }
}

/// A chest that stands in a cell, in the groups that the game puts around it.
pub fn placed(cell: u32, things: &[(u32, u32)]) -> Vec<u8> {
    let around = |label: [u8; 4], kind: u32, inside: Vec<u8>| {
        let mut head = head("GRUP", inside.len() + 24, 0, kind);
        head[8..12].copy_from_slice(&label);
        [head, inside].concat()
    };
    let thing = |(id, base): &(u32, u32)| {
        let data = [link("NAME", *base), field("DATA", &[0; 24])].concat();
        [head("REFR", data.len(), 0, *id), data].concat()
    };
    let things = things.iter().flat_map(thing).collect();
    let own = around(cell.to_le_bytes(), 6, around(cell.to_le_bytes(), 8, things));
    let room = [text("EDID", "Room"), field("DATA", &[1, 0])].concat();
    let room = [head("CELL", room.len(), 0, cell), room, own].concat();
    let blocks = around([0; 4], 2, around([0; 4], 3, room));
    around(*b"CELL", 0, blocks)
}

/// The names of all NPCs that are given out.
pub fn adults(game: &Game) -> Vec<&str> {
    game.adults().map(|npc| npc.editor_id.as_str()).collect()
}

pub fn id(game: &Game, plugin: &str, id: u32) -> Id {
    let text = format!("0x{id:X}~{plugin}");
    let mut all = game
        .adults()
        .map(|n| n.id)
        .chain(game.left_out().map(|n| n.id));
    all.find(|id| game.text_id(*id) == text).unwrap()
}

/// A file in an archive: its name, `0x4000_0000` if it is packed and the others are not (or the
/// other way round), and its contents.
pub type Packed<'a> = (&'a str, u32, &'a [u8]);

/// The bytes of a `.bsa`. The version is 105, or 104 for the older Skyrim. The flags are 0x3 for
/// names, and 0x4 if the files are packed.
pub fn archive(version: u32, flags: u32, folders: &[(&str, &[Packed])]) -> Vec<u8> {
    let number = |n: usize| u32::try_from(n).unwrap();
    let files = || folders.iter().flat_map(|(_, files)| *files);
    let count = files().count();
    let folder_names: usize = folders.iter().map(|(name, _)| name.len() + 1).sum();
    let file_names: usize = files().map(|(name, ..)| name.len() + 1).sum();
    let record = if version == 105 { 24 } else { 16 };
    let lists = folders.len() * (record + 1) + folder_names + count * 16 + file_names;
    let (mut records, mut list) = (Vec::new(), Vec::new());
    let (mut names, mut contents) = (Vec::new(), Vec::new());
    for (folder, files) in folders {
        let mut head = vec![0; record];
        head[8..12].copy_from_slice(&number(files.len()).to_le_bytes());
        records.extend(head);
        list.push(u8::try_from(folder.len() + 1).unwrap());
        list.extend([folder.as_bytes(), b"\0"].concat());
        for (name, flag, data) in *files {
            let size = number(data.len()) | flag;
            let at = number(36 + lists + contents.len());
            list.extend([[0; 4], [0; 4], size.to_le_bytes(), at.to_le_bytes()].concat());
            names.extend([name.as_bytes(), b"\0"].concat());
            contents.extend(*data);
        }
    }
    let sizes = [folders.len(), count, folder_names, file_names, 0].map(number);
    let head = [&[version, 36, flags][..], &sizes].concat();
    let head: Vec<_> = head.iter().flat_map(|n| n.to_le_bytes()).collect();
    [b"BSA\0", &head[..], &records, &list, &names, &contents].concat()
}
