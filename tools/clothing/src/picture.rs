//! Small pictures of outfits and pieces, for a window that lets people choose.
use crate::colours::{self, Known, Seen};
use crate::combine::BODY;
use crate::draw::{bare, draw, note};
use crate::kinds::{BELOW_CLOTHES, is_clothes};
use crate::mesh::{self, Shape};
use crate::rules::{by_chance, in_parallel, is_no_piece, is_unfit};
use crate::texture::Texture;
use crate::types::{is_for_swimming, is_intimate, is_private, is_skimpy, is_underwear};
use atrium_plugins::archive::{self, Packed, Place};
use atrium_plugins::{Armor, Data, Game, Id, Race, below_meshes, childish};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs::File;
use std::io::{self, Cursor};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;
use std::{fs, process};

/// Part of each name, so that a new way of drawing makes new files.
const WAY: &str = "colours 2";
/// The largest real meshes have a tenth of this. It is enough for a texture of 4096 by 4096 that is
/// not packed, and for one of 8192 that is.
const LARGEST: usize = 96 << 20;
/// The meshes that BodySlide starts from.
const SOURCES: &str = "calientetools\\bodyslide\\shapedata\\";

const GONE: &str = "is not there";
const NO_CLOTHING: &str = "is no clothing";
const NO_MESH: &str = "has a mesh that is not there";
pub const UNREADABLE: &str = "has a mesh that this cannot read";
const ONLY_WOMEN: &str = "has no mesh for men";
pub const NOTHING: &str = "has nothing to see besides a body";

/// The names of the files in the output folder. The game gives women the clothes of men if there
/// are no others, and then both have the same.
#[derive(Serialize)]
pub struct Picture {
    id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    men: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    women: Option<String>,
    /// Why there is none, or only one.
    #[serde(skip_serializing_if = "Option::is_none")]
    why: Option<&'static str>,
}

/// Where a file is.
#[derive(Clone)]
pub enum Source {
    Loose(PathBuf),
    Packed(PathBuf, Place),
}

impl Source {
    fn read(&self) -> Option<Vec<u8>> {
        match self {
            Self::Loose(path) => {
                let size = fs::metadata(path).ok()?.len();
                let size = usize::try_from(size).ok().filter(|size| *size <= LARGEST);
                size.and_then(|_| fs::read(path).ok())
            }
            Self::Packed(path, place) => archive::unpack(path, *place, LARGEST),
        }
    }

    fn texture(&self, enough: usize) -> Option<Texture> {
        match self {
            // Only a small part of the file is needed.
            Self::Loose(path) => Texture::read(&mut File::open(path).ok()?, enough),
            Self::Packed(..) => Texture::read(&mut Cursor::new(self.read()?), enough),
        }
    }
}

/// A mesh of a piece.
#[derive(Clone)]
pub struct Worn {
    source: Source,
    /// The parts of it with a texture that a plugin says.
    recoloured: Vec<(String, String)>,
    /// Without it, there is no picture.
    needed: bool,
    /// By its name it leaves much bare. Then whatever has the name of a part of a body is left out.
    bare: bool,
}
type ReadShapes = fn(&[u8], &[(String, String)]) -> Option<Vec<Shape>>;
/// The meshes of a picture, and the name that it has because of them.
type Made = Result<(String, Vec<Worn>), &'static str>;

pub fn pictures(
    game: &Game,
    data: &Data,
    things: &[&str],
    output: &Path,
) -> io::Result<Vec<Picture>> {
    fs::create_dir_all(output)?;
    let meshes = Meshes::read(game, data)?;
    let made: Vec<_> = things.iter().map(|thing| meshes.both(thing)).collect();
    let all = made.iter().flatten().flatten().flatten();
    let all: BTreeMap<_, _> = all.map(|(name, worn)| (name, worn)).collect();
    let all: Vec<_> = all.into_iter().collect();
    let drawn = in_parallel(&all, |(name, worn)| {
        let path = output.join(name);
        if fs::read(&path).is_ok_and(|png| meshes.is_as_before(&png)) {
            return Ok(None);
        }
        match meshes.picture(worn) {
            Ok(png) => {
                // Nobody finds half a file under this name.
                let part = output.join(format!("{name}.{}", process::id()));
                fs::write(&part, png)?;
                fs::rename(part, path)?;
                Ok(None)
            }
            Err(why) => Ok(Some(why)),
        }
    });
    let mut none = HashMap::new();
    for ((name, _), drawn) in all.iter().zip(drawn) {
        let why: io::Result<Option<&str>> = drawn;
        none.extend(why?.map(|why| (*name, why)));
    }
    let picture = |(thing, made): (&&str, &Result<[Made; 2], _>)| {
        let of = |made: &Made| {
            let name = &made.as_ref().map_err(|why| *why)?.0;
            none.get(name).map_or(Ok(name.clone()), |why| Err(*why))
        };
        let both = match made {
            Ok(both) => both.each_ref().map(of),
            Err(why) => [Err(*why), Err(*why)],
        };
        let why = why(&both);
        let [men, women] = both;
        Picture {
            id: thing.to_string(),
            why,
            men: men.ok(),
            women: women.ok(),
        }
    };
    Ok(things.iter().zip(&made).map(picture).collect())
}

/// Why men and women have none, or only one of them.
pub fn why<T>(both: &[Result<T, &'static str>; 2]) -> Option<&'static str> {
    match both {
        [Err(ONLY_WOMEN), Err(why)] if *why != ONLY_WOMEN => Some(*why),
        [Err(ONLY_WOMEN), Err(_)] => Some("has no mesh for adults"),
        [Err(why), _] | [_, Err(why)] => Some(*why),
        _ => None,
    }
}

/// What somebody has on with it: an outfit, a piece, or pieces with a bar in between, which no
/// plugin can have in its name. Where the game picks one of a list, this takes the one at `nth`,
/// and begins again behind the last.
fn pieces<'a>(game: &'a Game, thing: &str, nth: usize) -> Result<Vec<&'a Armor>, &'static str> {
    let ids = thing.split('|').map(|thing| game.find(thing).ok_or(GONE));
    let ids = ids.collect::<Result<Vec<_>, _>>()?;
    let items = match game.outfit(ids[0]) {
        Some(outfit) => match is_unfit(game, outfit) {
            Some(why) => return Err(why),
            None if is_intimate(&outfit.editor_id) => return Err(NO_CLOTHING),
            None => outfit.items.clone(),
        },
        None => ids.clone(),
    };
    let picked = |item: Id| {
        let armors = picks(game, item);
        armors.get(nth % armors.len().max(1)).copied()
    };
    let (mut pieces, mut slots, mut left_out) = (Vec::new(), 0, false);
    for item in &items {
        let Some(armor) = picked(*item) else {
            match is_no_piece(game, *item).filter(|_| items == ids) {
                Some(why) => return Err(why),
                None => continue,
            }
        };
        if is_hidden(game, armor) {
            left_out = true;
        } else if slots & armor.slots == 0 {
            // Nobody has on two things in the same place.
            slots |= armor.slots;
            pieces.push(armor);
        }
    }
    match pieces.is_empty() {
        true if left_out => Err(NO_CLOTHING),
        true => Err("has nothing that people wear"),
        false => Ok(pieces),
    }
}

/// All words that say what a piece is.
fn words_of<'a>(game: &'a Game, armor: &'a Armor) -> impl Iterator<Item = &'a str> {
    let names = [&*armor.name, &*armor.editor_id];
    names.into_iter().chain(game.all_meshes(armor))
}

/// If this has no picture, because it is nothing to wear. What is in the mesh decides about all
/// others. Parts of a body for scenes are in the place for undergarments too, and have no name in
/// the game.
fn is_hidden(game: &Game, armor: &Armor) -> bool {
    let is_part = armor.slots == BELOW_CLOTHES && armor.name.is_empty();
    is_part || !is_clothes(game, armor) || words_of(game, armor).any(is_intimate)
}

/// If the name says that it leaves much bare, whatever it is.
fn is_little(name: &str) -> bool {
    is_skimpy(name) || is_underwear(name)
}

/// If this does not count as something that covers the body.
fn is_below(game: &Game, armor: &Armor) -> bool {
    // Many clothes of mods are light armour that does not protect, because nobody changed that.
    let is_armor = armor.weight < 2 && armor.rating > 0;
    let is_one = |name| is_private(name) || !is_armor && is_for_swimming(name);
    armor.slots == BELOW_CLOTHES || words_of(game, armor).any(is_one)
}

/// What the game may take for this thing of an outfit.
fn picks(game: &Game, item: Id) -> Vec<&Armor> {
    let things = game.things(item).into_iter();
    let things = things.filter(|id| is_no_piece(game, *id).is_none());
    things.filter_map(|id| game.armor(id)).collect()
}

/// How many looks an outfit can have, so that each thing in its lists is in one of them.
pub fn looks(game: &Game, thing: Id) -> usize {
    // shortcut: the first ones of a very long list, more only if a mod has such lists for bodies.
    const MOST: usize = 30;
    let items = game.outfit(thing).map_or(&[][..], |outfit| &outfit.items);
    let looks = items.iter().map(|item| picks(game, *item).len());
    looks.max().unwrap_or(1).clamp(1, MOST)
}

/// Those of the adults, and first those that most of them have.
fn races(game: &Game) -> Vec<&Race> {
    let mut counts: BTreeMap<Id, usize> = BTreeMap::new();
    for race in game.adults().filter_map(|npc| npc.race) {
        *counts.entry(race).or_default() += 1;
    }
    let mut races: Vec<_> = counts.into_iter().collect();
    races.sort_by_key(|(id, count)| (usize::MAX - count, *id));
    races.iter().filter_map(|(id, _)| game.race(*id)).collect()
}

/// Of the picture that is made from this.
fn name(from: &str) -> String {
    format!("{:016x}.png", by_chance(WAY, from))
}

pub struct Meshes<'a> {
    game: &'a Game,
    data: &'a Data,
    packed: Packed,
    textures: Packed,
    races: Vec<&'a Race>,
}

impl<'a> Meshes<'a> {
    pub fn read(game: &'a Game, data: &'a Data) -> io::Result<Self> {
        Ok(Self {
            game,
            data,
            packed: Packed::read(game, data, "meshes")?,
            textures: Packed::read(game, data, "textures")?,
            races: races(game),
        })
    }

    /// The strong colour of a piece, and the name under which it is `known`. `None` if it has no
    /// mesh that this can read.
    pub fn strong_colour(&self, piece: &Armor, known: &Known) -> Option<(String, Seen)> {
        let of = |female| self.of(&[piece], female);
        let (name, worn) = of(false).or_else(|_| of(true)).ok()?;
        if let Some(seen) = known.strong.get(&name).filter(|seen| self.is_valid(seen)) {
            return Some((name, seen.clone()));
        }
        let shapes = Self::shapes(&worn, mesh::clothes).ok()?;
        let textures = self.textures(&shapes, 64);
        let found = colours::strong(&shapes, &of_each(&shapes, &textures));
        let from = self.stamps(&textures);
        Some((name, Seen { found, from }))
    }

    /// How much of the body an outfit or a piece leaves bare, from 0 to 1, and the name under which
    /// it is `known`. `None` if this cannot see it.
    pub fn bare(
        &self,
        (thing, female, look): (Id, bool, usize),
        known: &Known,
    ) -> Option<(String, Seen)> {
        let mut pieces = pieces(self.game, &self.game.text_id(thing), look).ok()?;
        let all = pieces.len();
        pieces.retain(|armor| !is_below(self.game, armor));
        let is_over = pieces.len() == all || pieces.iter().any(|armor| armor.slots & BODY != 0);
        let outfit = self.game.outfit(thing);
        if !is_over || outfit.is_some_and(|outfit| is_private(&outfit.editor_id)) {
            return None;
        }
        let (name, worn) = self.of(&pieces, female).ok()?;
        // Many of these come without the body that one sees below them.
        if worn.iter().any(|one| one.needed && one.bare) {
            return None;
        }
        if let Some(seen) = known.bare.get(&name).filter(|seen| self.is_valid(seen)) {
            return Some((name, seen.clone()));
        }
        let mut shapes = Self::shapes(&worn, mesh::with_skin).ok()?;
        // Only what may have holes needs its texture.
        for shape in shapes.iter_mut().filter(|shape| shape.hole.is_none()) {
            shape.texture.clear();
        }
        let textures = self.textures(&shapes, 64);
        let found = bare(&shapes, &of_each(&shapes, &textures));
        let from = self.stamps(&textures);
        Some((name, Seen { found, from }))
    }

    fn is_valid(&self, seen: &Seen) -> bool {
        self.are_as_before(seen.from.iter().map(|from| &**from))
    }

    /// The meshes of a thing for men and for women. It can also be a mesh by its path in Data,
    /// and then both have the same.
    pub fn both(&self, thing: &str) -> Result<[Made; 2], &'static str> {
        let path = thing.to_lowercase().replace('/', "\\");
        if path.starts_with("meshes\\") {
            let made = self.built(thing)?;
            return Ok([Ok(made.clone()), Ok(made)]);
        }
        let pieces = pieces(self.game, thing, 0)?;
        Ok([false, true].map(|female| self.of(&pieces, female)))
    }

    /// A mesh by its path, for clothes that BodySlide builds. Its projects name it without the
    /// ending. There is no record that says what it is, so the path has to. Behind a `>`, there can
    /// be a mesh that BodySlide starts from, and then the words before it say what it makes.
    fn built(&self, thing: &str) -> Made {
        let (path, source) = match thing.rsplit_once('>') {
            Some((_, source)) => (source, true),
            None => (thing, false),
        };
        // Nothing outside of Data is read.
        if path.contains("..") || path.contains([':', '|']) {
            return Err(GONE);
        }
        if childish(thing) {
            return Err("is for children");
        }
        if is_intimate(thing) {
            return Err(NO_CLOTHING);
        }
        let path = match source {
            true => path.to_lowercase(),
            false => below_meshes(path),
        };
        if source && !path.starts_with(SOURCES) {
            return Err(GONE);
        }
        // The game keeps bodies here, some of them with underwear.
        if below_meshes(thing).contains("\\character assets") {
            return Err(NOTHING);
        }
        let endings: &[_] = match path.ends_with(".nif") {
            true => &[""],
            false => &["_1.nif", ".nif"],
        };
        let mut files = endings.iter().map(|ending| format!("{path}{ending}"));
        let (source, stamp) = files.find_map(|file| self.find(&file)).ok_or(GONE)?;
        let worn = Worn {
            source,
            recoloured: Vec::new(),
            needed: true,
            bare: is_little(thing),
        };
        Ok((name(&stamp), vec![worn]))
    }

    fn of(&self, pieces: &[&Armor], female: bool) -> Made {
        let (mut worn, mut from, mut none) = (Vec::new(), String::new(), None);
        for armor in pieces {
            match self.of_piece(armor, female) {
                Ok((stamps, own)) => {
                    from += &stamps;
                    worn.extend(own);
                }
                // One piece without a picture does not take it away from all the others.
                Err(why) if armor.slots & BODY == 0 => {
                    none = none.or(Some(why));
                }
                Err(why) => return Err(why),
            }
        }
        match none {
            Some(why) if worn.is_empty() => Err(why),
            _ => Ok((name(&from), worn)),
        }
    }

    /// Its meshes, and what changes with them.
    fn of_piece(&self, armor: &Armor, female: bool) -> Made {
        let (mut worn, mut from) = (Vec::new(), String::new());
        let meshes = |race: &&&Race| !self.game.meshes(race, armor, female).is_empty();
        let race = self.races.iter().find(meshes).ok_or(ONLY_WOMEN)?;
        let is_bare = is_little(&armor.name) || is_little(&armor.editor_id);
        let meshes = self.game.meshes(race, armor, female).into_iter();
        for (mesh, parts) in meshes.zip(self.game.recoloured(race, armor, female)) {
            let (source, stamp) = self.find(&below_meshes(mesh)).ok_or(NO_MESH)?;
            from += &stamp;
            for (part, texture) in &parts {
                from += &format!("{part}={texture}|");
            }
            worn.push(Worn {
                source,
                recoloured: parts,
                needed: armor.slots & BODY != 0,
                bare: is_bare || is_little(mesh),
            });
        }
        Ok((from, worn))
    }

    /// Where it is, and what changes if somebody replaces it. This does not read the mesh, because
    /// a window asks for hundreds of them again and again.
    fn find(&self, file: &str) -> Option<(Source, String)> {
        let stamp = |path: &Path| {
            let about = fs::metadata(path).ok()?;
            let time = about.modified().ok()?.duration_since(UNIX_EPOCH);
            Some(format!(
                "{file}|{}|{}|",
                about.len(),
                time.map_or(0, |time| time.as_secs())
            ))
        };
        if let Some(path) = self.data.find(file) {
            let stamp = stamp(&path)?;
            return Some((Source::Loose(path), stamp));
        }
        let is_texture = file.starts_with("textures\\");
        let packed = if is_texture {
            &self.textures
        } else {
            &self.packed
        };
        let (archive, place) = packed.find(file)?;
        let stamp = stamp(archive)?;
        Some((Source::Packed(archive.into(), place), stamp))
    }

    /// Which textures a picture has is only known after its meshes are read. So it has a note of
    /// them, also of those that were not there.
    fn is_as_before(&self, png: &[u8]) -> bool {
        note(png).is_some_and(|note| self.are_as_before(note.lines()))
    }

    fn are_as_before<'b>(&self, mut stamps: impl Iterator<Item = &'b str>) -> bool {
        stamps.all(|stamp| {
            let file = stamp.split('|').next().unwrap_or(stamp);
            stamp == self.stamp(file)
        })
    }

    fn stamps(&self, textures: &Textures) -> Vec<String> {
        textures.keys().map(|name| self.stamp(name)).collect()
    }

    fn stamp(&self, texture: &str) -> String {
        let found = self.find(texture);
        found.map_or_else(|| format!("{texture}|"), |(_, stamp)| stamp)
    }

    pub fn shapes(worn: &[Worn], read: ReadShapes) -> Result<Vec<Shape>, &'static str> {
        let (mut shapes, mut unread) = (Vec::new(), false);
        for one in worn {
            let file = one.source.read();
            let Some(own) = file.and_then(|file| read(&file, &one.recoloured)) else {
                if one.needed {
                    return Err(UNREADABLE);
                }
                unread = true;
                continue;
            };
            shapes.extend(
                own.into_iter()
                    .filter(|own| !(one.bare && own.named_as_body)),
            );
        }
        match shapes.is_empty() && unread {
            true => Err(UNREADABLE),
            false => Ok(shapes),
        }
    }

    /// Each by its name, also those that are not there.
    pub fn textures<'b>(&self, shapes: &'b [Shape], enough: usize) -> Textures<'b> {
        let names = shapes.iter().map(|shape| &*shape.texture);
        let names: BTreeSet<_> = names.filter(|name| !name.is_empty()).collect();
        let read = |name: &str| self.find(name)?.0.texture(enough);
        names.into_iter().map(|name| (name, read(name))).collect()
    }

    fn picture(&self, worn: &[Worn]) -> Result<Vec<u8>, &'static str> {
        let shapes = Self::shapes(worn, mesh::clothes)?;
        let textures = self.textures(&shapes, 256);
        let note = self.stamps(&textures);
        let textures = of_each(&shapes, &textures);
        draw(&shapes, &textures, &note.join("\n")).ok_or(NOTHING)
    }
}

type Textures<'a> = BTreeMap<&'a str, Option<Texture>>;

fn of_each<'a>(shapes: &[Shape], textures: &'a Textures) -> Vec<Option<&'a Texture>> {
    let of = |shape: &Shape| textures.get(&*shape.texture)?.as_ref();
    shapes.iter().map(of).collect()
}
