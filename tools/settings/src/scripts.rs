//! The menus of SkyUI, read from the plugins and scripts of the mods, before the game has shown
//! them. What our part in the game saw counts more, because it is from a real save.
use crate::machine::{
    Asked, Fork, Kind, Line, MENU, Machine, Object, Stop, Value, World, alias_of,
};
use crate::menus::Look;
use crate::papyrus::{self, Name, Script, name};
use atrium_plugins::archive::{self, Packed};
use atrium_plugins::file::{self, Raw, f32_at, u16_at, u32_at};
use atrium_plugins::{Data, Game};
use serde::{Deserialize, Serialize};
use std::cell::{OnceCell, RefCell};
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs::{self, File};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::{env, io};

type FormId = (Name, u32);
/// A script of a form, with the values from its plugin.
type Attached = (Name, Vec<(Name, Value)>);

/// Their menus have no settings, or Atrium reads them from files.
const OTHER: [&str; 2] = ["mcm_configbase", "ski_configmenu"];
/// So often is one menu read, each time with one more condition the other way round.
const FORKS: usize = 300;
/// So much can all of that be. It takes about a second.
const STEPS: usize = 20_000_000;
/// More values than this has no text that shows another one with each press.
const TURNS: usize = 24;

#[derive(Default)]
struct Form {
    scripts: Vec<Attached>,
    global: Option<f32>,
    /// Whether it is a quest that starts with a new game.
    starts: bool,
    /// The aliases of a quest, by their numbers.
    aliases: Vec<(u32, Name)>,
}

struct Mods {
    plugins: Vec<Name>,
    forms: HashMap<FormId, Form>,
    quests: HashMap<String, FormId>,
    loose: HashMap<String, PathBuf>,
    packed: Packed,
    scripts: RefCell<HashMap<Name, Option<Rc<Script>>>>,
    folder: PathBuf,
    /// Few menus ask for them.
    keys: OnceCell<HashMap<String, u32>>,
}

/// A menu.
#[derive(Deserialize, Serialize)]
pub struct Read {
    /// In the form of `AtriumSettings.menus.txt`.
    pub lines: Vec<Vec<String>>,
    /// How each option looks, by its page, headline and name.
    pub looks: Vec<([String; 3], Look)>,
}

/// What `read` found the last time, in the folder of whoever runs this program.
const KEPT: &str = "atrium-menus.json";

/// The same as `read`. If `first` is there, it keeps all menus in that folder and only reads them
/// again after a plugin, a script or an archive has changed.
pub fn read_once(
    data: &Path,
    only: Option<&[&str]>,
    first: Option<&Path>,
) -> io::Result<Vec<Read>> {
    let Some(file) = first.map(|first| first.join(KEPT)) else {
        return read(data, only);
    };
    let now = stamp(data)?;
    let kept = fs::read(&file).ok();
    let kept = kept.and_then(|kept| serde_json::from_slice::<(u64, Vec<Read>)>(&kept).ok());
    let all = match kept.filter(|(stamp, _)| *stamp == now) {
        Some((_, all)) => all,
        // A change only needs the menus that it is for.
        None if only.is_some() => return read(data, only),
        None => {
            let all = read(data, None)?;
            // Without it, the next time only takes longer.
            let _ = serde_json::to_vec(&(now, &all)).map(|text| fs::write(&file, text));
            all
        }
    };
    let is_wanted = |menu: &Read| crate::menus::is_wanted(&menu.lines[0][1], only);
    Ok(all.into_iter().filter(is_wanted).collect())
}

/// Another number if anything changed that `read` looks at, or this program itself.
fn stamp(data: &Path) -> io::Result<u64> {
    let folder = Data::new(data);
    let mut hasher = DefaultHasher::new();
    let mut files = vec![(String::new(), env::current_exe()?)];
    files.extend(folder.files("")?);
    files.extend(folder.files("Scripts")?);
    files.extend(folder.files("Interface/Controls/PC")?);
    for (name, path) in files {
        let about = path.metadata()?;
        (name, about.len(), about.modified()?).hash(&mut hasher);
    }
    Ok(hasher.finish())
}

/// All menus, or `only` that of one script. A choice that changes with each press is a `turn`, and
/// has the form of a `list`. Everything else is as our part in the game would write it.
pub fn read(data: &Path, only: Option<&[&str]>) -> io::Result<Vec<Read>> {
    let mods = Mods::read(data)?;
    let mut menus = Vec::new();
    let mut forms: Vec<_> = mods
        .forms
        .iter()
        .filter(|(_, form)| !form.scripts.is_empty())
        .collect();
    forms.sort_by_key(|(id, _)| (mods.plugin(&id.0), id.1));
    let machine = Machine::new(&mods, &[]);
    for (id, form) in forms {
        for (class, _) in &form.scripts {
            if machine.is_menu(class) && !OTHER.iter().any(|other| mods.extends(class, other)) {
                menus.push((id, class.clone()));
            }
        }
    }
    let twice = |class: &Name| menus.iter().filter(|(_, other)| other == class).count() > 1;
    let wanted = menus
        .iter()
        .filter(|(_, class)| crate::menus::is_wanted(class, only));
    Ok(wanted
        .filter(|(_, class)| !twice(class))
        .filter_map(|(id, class)| mods.menu(id, class))
        .collect())
}

impl Mods {
    fn read(data: &Path) -> io::Result<Self> {
        let folder = Data::new(data);
        let end = |name: &str| name.rsplit_once('.').map(|(_, end)| end.to_lowercase());
        let mut plugins = Vec::new();
        for (file, path) in folder.files("")? {
            if matches!(end(&file).as_deref(), Some("esp" | "esm" | "esl")) {
                let mut open = File::open(&path)?;
                if let Some(header) = file::header(&mut open)? {
                    plugins.push((name(&file), header, open));
                }
            }
        }
        // shortcut: the game sorts them as the player wants. Take that order if two mods change the
        // same menu and the wrong one is shown.
        let game = [
            "skyrim.esm",
            "update.esm",
            "dawnguard.esm",
            "hearthfires.esm",
            "dragonborn.esm",
        ];
        plugins.sort_by_key(|(name, header, _)| {
            let place = game
                .iter()
                .position(|game| *game == &**name)
                .unwrap_or(game.len());
            (place, !header.master, name.clone())
        });
        let mut mods = Self {
            plugins: plugins.iter().map(|(name, ..)| name.clone()).collect(),
            forms: HashMap::new(),
            quests: HashMap::new(),
            loose: folder
                .files("Scripts")?
                .into_iter()
                .map(|(name, path)| (name.to_lowercase(), path))
                .collect(),
            packed: Packed::read(&Game::default(), &folder, "scripts")?,
            scripts: RefCell::default(),
            folder: data.to_owned(),
            keys: OnceCell::new(),
        };
        for (plugin, header, mut open) in plugins {
            let is_game = game.contains(&&*plugin);
            let mut homes: Vec<_> = header.masters.iter().map(|master| name(master)).collect();
            homes.push(plugin);
            let wanted = |kind| &kind == b"GLOB" || &kind == b"QUST" && !is_game;
            let (groups, _) = file::groups(&mut open, wanted)?;
            for raw in groups
                .iter()
                .filter_map(|group| file::records(group))
                .flatten()
            {
                mods.add(&raw, &homes);
            }
        }
        Ok(mods)
    }

    /// Adds a record. What a later plugin says replaces what an earlier one said.
    fn add(&mut self, raw: &Raw, homes: &[Name]) -> Option<()> {
        let unpacked = if raw.compressed {
            Some(file::unpack(raw.data)?)
        } else {
            None
        };
        let fields = file::fields(unpacked.as_deref().unwrap_or(raw.data))?;
        let field = |wanted: &[u8; 4]| Some(fields.iter().find(|(kind, _)| kind == wanted)?.1);
        let id = form_id(raw.id, homes)?;
        let mut form = Form::default();
        if &raw.kind == b"GLOB" {
            form.global = f32_at(field(b"FLTV")?, 0);
        } else {
            if let Some(editor_id) = field(b"EDID") {
                self.quests
                    .insert(file::text(editor_id).to_lowercase(), id.clone());
            }
            for (kind, text) in &fields {
                match kind {
                    b"ALST" | b"ALLS" => form.aliases.push((u32_at(text, 0)?, "".into())),
                    b"ALID" => {
                        if let Some((_, own)) = form.aliases.last_mut() {
                            *own = name(&file::text(text));
                        }
                    }
                    _ => (),
                }
            }
            form.starts = field(b"DNAM")
                .and_then(|flags| u16_at(flags, 0))
                .unwrap_or_default()
                & 1
                != 0;
            let mut own = field(b"VMAD").map(|data| Attachments {
                data,
                at: 0,
                homes,
                form: 0,
                version: 0,
            });
            form.scripts = own
                .as_mut()
                .and_then(Attachments::first)
                .unwrap_or_default();
            for (alias, _) in &form.aliases {
                self.forms.remove(&alias_of(&id, *alias));
            }
            // Without them, the scripts of the quest itself are still known.
            for (alias, scripts) in own.and_then(Attachments::aliases).unwrap_or_default() {
                let form = Form {
                    scripts,
                    ..Form::default()
                };
                self.forms.insert(alias_of(&id, alias), form);
            }
        }
        if raw.deleted {
            self.forms.remove(&id);
        } else {
            self.forms.insert(id, form);
        }
        Some(())
    }

    fn extends(&self, class: &str, base: &str) -> bool {
        let next = |script: &Rc<Script>| self.script(&script.parent);
        std::iter::successors(self.script(class), next)
            .take(20)
            .any(|script| &*script.parent == base)
    }

    /// Many settings only show up after another one is switched on, or if the game says so. So each
    /// condition is tried the other way round too, once, from where it was first seen.
    fn menu(&self, id: &FormId, class: &Name) -> Option<Read> {
        let mut all: Option<Menu> = None;
        let mut known = HashSet::new();
        let mut waiting = VecDeque::from([Vec::<Fork>::new()]);
        let mut done = 0;
        for _ in 0..FORKS {
            let Some(others) = waiting.pop_front().filter(|_| done < STEPS) else {
                break;
            };
            let mut machine = Machine::new(self, &others);
            let mut found = Menu::read(&mut machine, id, class)?;
            for one in found.pages.iter_mut().flat_map(|(_, page)| page) {
                one.others.clone_from(&others);
            }
            done += machine.done;
            match &mut all {
                Some(all) => all.join(found),
                None => all = Some(found),
            }
            for fork in machine.forks.iter().filter(|fork| known.insert(**fork)) {
                waiting.push_back(others.iter().copied().chain([*fork]).collect());
            }
        }
        let mut all = all.filter(|all| !all.pages.is_empty())?;
        for (page, found) in &mut all.pages {
            for one in found.iter_mut().filter(|one| one.line.kind == Kind::Text) {
                one.turns = self.turns(id, class, page, one).unwrap_or_default();
            }
            // Two states say things that do not go together, such as "It runs" and "Start it first".
            // One without any setting only says why.
            let is_text = |one: &Found| one.line.kind == Kind::Text && one.turns.is_empty();
            let is_first = |one: &Found| one.others.is_empty();
            let mut settings = found.iter().filter(|one| !is_text(one)).peekable();
            let has_none = settings.peek().is_none();
            let is_apart = !has_none && !settings.any(is_first);
            found.retain(|one| !is_text(one) || (is_first(one) && !is_apart));
        }
        all.pages.retain(|(_, page)| !page.is_empty());
        (!all.pages.is_empty()).then(|| all.done(class, &id.0))
    }

    /// All that a text shows, one after the other, if it comes back to the first one. Then it is a
    /// choice, and else a button or something that is only shown.
    fn turns(&self, id: &FormId, class: &str, page: &str, one: &Found) -> Option<Vec<String>> {
        let shown = |line: &Line| {
            let is_it = line.kind == Kind::Text && line.text.text() == one.line.text.text();
            (is_it && !line.shown.is_unknown()).then(|| line.shown.text().to_string())
        };
        let first = shown(&one.line).filter(|first| !first.trim().is_empty())?;
        if is_button(&one.name) || one.line.flags & 1 != 0 {
            return None;
        }
        // A new one for each, because a press can change anything.
        let mut machine = Machine::new(self, &one.others);
        let menu = machine.object(id, class)?;
        let _ = machine.call(&menu, "oninit", Vec::new());
        machine.rest();
        let _ = machine.call(&menu, "onconfigopen", Vec::new());
        machine.rest();
        machine.show(&menu, page, one.page).ok()?;
        let mut all = vec![first];
        while all.len() <= TURNS {
            let now = machine.press(&menu, one.at).ok()?.and_then(shown)?;
            if now == all[0] {
                return (all.len() > 1).then_some(all);
            }
            if now.trim().is_empty() || all.contains(&now) {
                return None;
            }
            all.push(now);
        }
        None
    }
}

/// As `is_button` in the engine, which never sets these.
fn is_button(name: &str) -> bool {
    const ALL: [&str; 24] = [
        "install",
        "uninstall",
        "reinstall",
        "reset",
        "restart",
        "refresh",
        "delete",
        "import",
        "export",
        "cleanup",
        "clean up",
        "load preset",
        "load profile",
        "load settings",
        "load defaults",
        "load config",
        "save preset",
        "save profile",
        "save settings",
        "save config",
        "restore defaults",
        "restore default",
        "shut down",
        "shutdown",
    ];
    let words = name.to_ascii_lowercase();
    let words = words.split(|c: char| c.is_ascii() && !c.is_ascii_alphanumeric());
    let words: Vec<_> = words.filter(|word| !word.is_empty()).collect();
    let words = format!(" {} ", words.join(" "));
    ALL.iter().any(|one| words.contains(&format!(" {one} ")))
}

impl World for Mods {
    fn script(&self, script: &str) -> Option<Rc<Script>> {
        if script.is_empty() || script == MENU {
            return None;
        }
        if let Some(known) = self.scripts.borrow().get(script) {
            return known.clone();
        }
        let file = format!("{script}.pex");
        let bytes = match self.loose.get(&file) {
            Some(path) => fs::read(path).ok(),
            None => {
                let found = self.packed.find(&format!("scripts\\{file}"));
                found.and_then(|(archive, place)| archive::unpack(archive, place, 16 << 20))
            }
        };
        let read = bytes.and_then(|bytes| papyrus::read(&bytes)).map(Rc::new);
        self.scripts
            .borrow_mut()
            .insert(script.into(), read.clone());
        read
    }

    fn scripts_of(&self, form: &FormId) -> Vec<Attached> {
        self.forms
            .get(form)
            .map(|form| form.scripts.clone())
            .unwrap_or_default()
    }

    fn global(&self, form: &FormId) -> Option<f32> {
        self.forms.get(form)?.global
    }

    fn starts(&self, form: &FormId) -> bool {
        self.forms.get(form).is_some_and(|form| form.starts)
    }

    fn alias(&self, quest: &FormId, function: &str, which: &Value) -> Option<FormId> {
        let all = &self.forms.get(quest)?.aliases;
        let mut both = all.iter();
        let found = match function {
            "getaliasbyname" => both.find(|(_, own)| **own == *name(&which.text())),
            "getnthalias" => usize::try_from(which.int())
                .ok()
                .and_then(|at| both.nth(at)),
            _ => both.find(|(id, _)| i64::from(*id) == i64::from(which.int())),
        };
        found.map(|(id, _)| alias_of(quest, *id))
    }

    fn quest(&self, editor_id: &str) -> Option<FormId> {
        self.quests.get(&editor_id.to_lowercase()).cloned()
    }

    fn key(&self, event: &str) -> Option<u32> {
        let keys = self.keys.get_or_init(|| crate::keys::by_name(&self.folder));
        keys.get(&event.to_lowercase()).copied()
    }

    fn plugin(&self, name: &str) -> Option<usize> {
        let name = name.to_lowercase();
        self.plugins.iter().position(|plugin| **plugin == *name)
    }
}

/// The highest byte of a number in a plugin says which of its masters it is from.
fn form_id(raw: u32, homes: &[Name]) -> Option<FormId> {
    let home = homes.get((raw >> 24) as usize).or(homes.last())?;
    Some((home.clone(), raw & 0xff_ffff))
}

/// The scripts of a record with their values.
/// <https://en.uesp.net/wiki/Skyrim_Mod:Mod_File_Format/VMAD_Field>
struct Attachments<'a> {
    data: &'a [u8],
    at: usize,
    homes: &'a [Name],
    version: u16,
    /// How an object is written.
    form: u16,
}

impl Attachments<'_> {
    fn skip(&mut self, size: usize) -> usize {
        let start = self.at;
        self.at += size;
        start
    }

    fn short(&mut self) -> Option<u16> {
        let at = self.skip(2);
        u16_at(self.data, at)
    }

    fn long(&mut self) -> Option<u32> {
        let at = self.skip(4);
        u32_at(self.data, at)
    }

    fn byte(&mut self) -> Option<u8> {
        let at = self.skip(1);
        self.data.get(at).copied()
    }

    fn text(&mut self) -> Option<Rc<str>> {
        let size = usize::from(self.short()?);
        let start = self.skip(size);
        Some(papyrus::text(self.data.get(start..start + size)?))
    }

    /// Those of the form itself.
    fn first(&mut self) -> Option<Vec<Attached>> {
        self.version = self.short()?;
        self.form = self.short()?;
        self.scripts()
    }

    /// Those of the aliases of a quest. They come after what its stages do.
    fn aliases(mut self) -> Option<Vec<(u32, Vec<Attached>)>> {
        self.skip(1);
        let stages = self.short()?;
        self.text()?;
        for _ in 0..stages {
            self.skip(9);
            self.text()?;
            self.text()?;
        }
        let count = self.short()?;
        let one = |_| {
            let start = self.skip(8 + 4);
            let alias = u16_at(self.data, start + if self.form == 2 { 2 } else { 4 })?;
            Some((alias.into(), self.scripts()?))
        };
        (0..count).map(one).collect()
    }

    fn scripts(&mut self) -> Option<Vec<Attached>> {
        let count = self.short()?;
        let one = |_| {
            let script = self.text()?;
            // Whether it is from a master.
            self.skip(usize::from(self.version >= 4));
            let count = self.short()?;
            let values = (0..count).map(|_| self.property());
            Some((name(&script), values.collect::<Option<_>>()?))
        };
        (0..count).map(one).collect()
    }

    fn property(&mut self) -> Option<(Name, Value)> {
        let property = name(&self.text()?);
        let kind = self.byte()?;
        self.skip(usize::from(self.version >= 4));
        let value = match kind {
            11..=15 => {
                let count = self.long()?;
                let all = (0..count).map(|_| self.value(kind - 10));
                Value::array(all.collect::<Option<_>>()?)
            }
            _ => self.value(kind)?,
        };
        Some((property, value))
    }

    fn value(&mut self, kind: u8) -> Option<Value> {
        Some(match kind {
            1 => {
                let start = self.skip(8);
                let (alias, id) = if self.form == 2 { (2, 4) } else { (4, 0) };
                let alias = u16_at(self.data, start + alias)?;
                match u32_at(self.data, start + id)? {
                    0 => Value::None,
                    id => {
                        let form = form_id(id, self.homes)?;
                        Value::Form(match alias {
                            u16::MAX => form,
                            alias => alias_of(&form, alias.into()),
                        })
                    }
                }
            }
            2 => Value::Text(self.text()?),
            3 => Value::Int(self.long()? as i32),
            4 => Value::Float(f32::from_bits(self.long()?)),
            5 => Value::Bool(self.byte()? != 0),
            _ => return None,
        })
    }
}

/// A line of a menu with all that can be asked about it.
struct Found {
    group: String,
    /// The place of that headline.
    head: Option<usize>,
    name: String,
    line: Line,
    help: String,
    asked: Asked,
    /// Its page and its place there, and the conditions that show it.
    page: i32,
    at: usize,
    others: Vec<Fork>,
    /// All that a text can show, if it is a choice.
    turns: Vec<String>,
}

struct Menu {
    title: String,
    pages: Vec<(String, Vec<Found>)>,
}

impl Menu {
    fn read(machine: &mut Machine, id: &FormId, class: &str) -> Option<Self> {
        let menu = machine.object(id, class)?;
        // What a menu does before it stops counts.
        let _ = machine.call(&menu, "oninit", Vec::new());
        machine.rest();
        let mut pages = vec![(String::new(), Self::page(machine, &menu, "", -1))];
        let _ = machine.call(&menu, "onconfigopen", Vec::new());
        machine.rest();
        if let Ok(Value::Array(all)) = machine.variable(&menu, "pages") {
            let names = all.borrow().clone();
            for (number, page) in names.iter().enumerate() {
                let page = page.text();
                if !page.is_empty() {
                    pages.push((
                        page.to_string(),
                        Self::page(machine, &menu, &page, number as i32),
                    ));
                }
            }
        }
        // Many menus show their first page before one is chosen.
        let names = |page: &[Found]| {
            page.iter()
                .map(|one| (one.group.clone(), one.name.clone()))
                .collect::<Vec<_>>()
        };
        let first = names(&pages[0].1);
        if pages[1..].iter().any(|(_, page)| names(page) == first) {
            pages.remove(0);
        }
        pages.retain(|(_, page)| !page.is_empty());
        let title = machine
            .variable(&menu, "modname")
            .map_or_else(|_| "".into(), |title| title.text());
        Some(Self {
            title: if title.is_empty() {
                class.into()
            } else {
                title.to_string()
            },
            pages,
        })
    }

    fn page(machine: &mut Machine, menu: &Rc<Object>, page: &str, number: i32) -> Vec<Found> {
        // A page that stops in the middle still has the lines before that.
        let lines = machine.show(menu, page, number).map(<[_]>::to_vec);
        let lines = lines.unwrap_or_else(|Stop| {
            machine.rest();
            machine.lines().to_vec()
        });
        let mut all = Vec::new();
        for (at, line) in lines.iter().enumerate() {
            let Some(line) = line.as_ref().filter(|line| line.kind != Kind::Header) else {
                continue;
            };
            // Hidden, or with a name that only the game knows.
            if line.flags & 2 != 0 || line.text.is_unknown() {
                continue;
            }
            let help = machine.help(menu, at).unwrap_or(Value::None);
            machine.rest();
            let has_window = matches!(line.kind, Kind::Slider | Kind::Menu | Kind::Color);
            let asked = has_window.then(|| machine.open(menu, at, line.kind).unwrap_or_default());
            machine.rest();
            let (head, group) = headline(&lines, at).unzip();
            all.push(Found {
                group: group.unwrap_or_default(),
                head,
                name: line.text.text().to_string(),
                line: line.clone(),
                help: if help.bool() {
                    help.text().to_string()
                } else {
                    String::new()
                },
                asked: asked.unwrap_or_default(),
                page: number,
                at,
                others: Vec::new(),
                turns: Vec::new(),
            });
        }
        all
    }

    /// Adds what only the other one has, behind the line that it follows there.
    fn join(&mut self, other: Self) {
        let same = |a: &Found, b: &Found| a.group == b.group && a.name == b.name;
        for (title, mut page) in other.pages {
            let own = self.pages.iter().position(|(own, _)| *own == title);
            if let Some(own) = own {
                one_headline(&self.pages[own].1, &mut page);
            }
            let is_new = |found: &&Found| {
                own.is_none_or(|own| !self.pages[own].1.iter().any(|old| same(old, found)))
            };
            let new = page.iter().filter(is_new).count();
            // It took one page for another.
            let is_other = |(at, (_, there)): (usize, &(String, Vec<Found>))| {
                let known = page
                    .iter()
                    .filter(is_new)
                    .filter(|found| there.iter().any(|old| same(old, found)));
                Some(at) != own && known.count() * 2 > new
            };
            if new == 0 || self.pages.iter().enumerate().any(is_other) {
                continue;
            }
            let Some(own) = own else {
                self.pages.push((title, page));
                continue;
            };
            let own = &mut self.pages[own].1;
            let mut after = 0;
            for found in page {
                match own.iter().position(|old| same(old, &found)) {
                    Some(at) => after = at + 1,
                    None => {
                        own.insert(after, found);
                        after += 1;
                    }
                }
            }
        }
    }

    fn done(self, class: &str, plugin: &str) -> Read {
        let line = |parts: &[&str]| {
            parts
                .iter()
                .map(|&part| part.to_owned())
                .collect::<Vec<_>>()
        };
        let mut lines = vec![line(&["menu", class, plugin, &self.title, ""])];
        let mut looks = Vec::new();
        for (page, all) in self.pages {
            lines.push(line(&["page", &page]));
            let mut group = String::new();
            for found in all {
                if found.group != group {
                    lines.push(line(&["group", &found.group]));
                    group.clone_from(&found.group);
                }
                let is_number = found.line.kind == Kind::Slider && !found.line.shown.is_unknown();
                let format = is_number.then(|| found.line.shown.text().to_string());
                let look = Look {
                    at: Some(found.at),
                    after: found.line.after,
                    head: found.head,
                    format: format.unwrap_or_default(),
                    clears: found.line.kind == Kind::Key && found.line.flags & 4 != 0,
                    is_unknown: found.line.kind == Kind::Text && found.line.shown.is_unknown(),
                    ..Look::default()
                };
                looks.push(([page.clone(), group.clone(), found.name.clone()], look));
                lines.push(found.parts());
            }
        }
        Read { lines, looks }
    }
}

/// The only one with its name can be below another headline there, or below none. It is the same
/// if the script says the same about it.
fn one_headline(own: &[Found], page: &mut [Found]) {
    let same = |a: &Found, b: &Found| a.name == b.name && a.line.kind == b.line.kind;
    for i in 0..page.len() {
        let found = &page[i];
        let mut old = own.iter().filter(|old| same(old, found));
        if let (Some(old), None) = (old.next(), old.next())
            && page.iter().filter(|other| same(other, found)).count() == 1
            && old.line.state == found.line.state
            && old.help == found.help
            && !(found.line.state.is_empty() && found.help.is_empty())
        {
            page[i].group.clone_from(&old.group);
        }
    }
}

/// The one above in the same column, or else the last one before it, as in the engine.
fn headline(lines: &[Option<Line>], at: usize) -> Option<(usize, String)> {
    let header = |at: usize| {
        let line = lines[at].as_ref().filter(|line| line.kind == Kind::Header);
        line.map(|line| (at, line.text.text().to_string()))
    };
    let above = |step: usize| (0..at).rev().skip(step - 1).step_by(step).find_map(header);
    above(2).or_else(|| above(1))
}

impl Found {
    /// The line for an option, with nothing for what is not known.
    fn parts(self) -> Vec<String> {
        let Self {
            name,
            line,
            help,
            asked,
            turns,
            ..
        } = self;
        // As short as it can be.
        let number = |value: &Value| {
            if value.is_unknown() {
                String::new()
            } else {
                value.float().to_string()
            }
        };
        let text = |value: &Value| value.text().to_string();
        let from = |value: &Option<Value>, make: &dyn Fn(&Value) -> String| {
            value.as_ref().map(make).unwrap_or_default()
        };
        let (kind, value) = match line.kind {
            Kind::Toggle if is_button(&name) => ("shown", String::new()),
            Kind::Toggle => ("toggle", number(&line.number)),
            Kind::Slider => ("slider", number(&line.number)),
            Kind::Menu => ("list", text(&line.shown)),
            Kind::Color => ("color", number(&line.number)),
            Kind::Key => ("key", number(&line.number)),
            Kind::Input => ("text", text(&line.shown)),
            Kind::Text if !turns.is_empty() => ("turn", text(&line.shown)),
            Kind::Text | Kind::Header => ("shown", text(&line.shown)),
        };
        let mut parts = vec![kind.to_owned(), name, value, help];
        match line.kind {
            Kind::Slider => {
                let [_, preset, min, max, step] = &asked.slider;
                parts.extend([preset, min, max, step].map(|value| from(value, &number)));
            }
            Kind::Menu => {
                let entries: Vec<_> = asked
                    .entries
                    .iter()
                    .filter(|one| !one.is_unknown())
                    .map(text)
                    .collect();
                let preset = asked.preset.filter(|preset| !preset.is_unknown());
                let preset = preset.and_then(|at| entries.get(at.float() as usize).cloned());
                parts.push(preset.unwrap_or_default());
                parts.extend(entries.into_iter().filter(|entry| !entry.is_empty()));
            }
            Kind::Color => parts.push(from(&asked.preset, &number)),
            Kind::Text if !turns.is_empty() => {
                parts.push(String::new());
                parts.extend(turns);
            }
            _ => (),
        }
        parts
    }
}
