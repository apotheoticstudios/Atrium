//! The skins that NPCs can get: packs for OSkin NG, folders of other mods that it takes as packs,
//! and mixes of them. How a file gets its place, and which one wins, is as in OSkin NG 1.3.0.
//! Without OSkin NG each mod with a whole skin is one too, see section 10 of `LINKS.md`.
use crate::files::{Files, below};
use crate::others::{self, texts};
use crate::rules::Sex;
use atrium_plugins::{Game, Npc, Part, childish};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::{fs, io};

/// The races that share the mesh, and so the skin, of `female` and `male`.
const SHARED: [&str; 8] = [
    "breton", "darkelf", "highelf", "imperial", "nord", "orc", "redguard", "woodelf",
];

const VAMPIRE: &str = "vampire";

/// As in OSkin NG. A larger number is something else, such as a size.
const MOST_STEPS: usize = 100;

type Textures = BTreeMap<String, String>;

pub struct Skin {
    pub name: String,
    /// Which of its files takes the place of which one in `textures\actors\character`.
    pub textures: Textures,
    /// For women or not, and for which people. Without a sex it is for both.
    people: HashSet<(Option<bool>, &'static str)>,
    /// The skin of a mod that writes over the files of the game, as most do.
    pub of_mod: Option<OfMod>,
}

#[derive(Default)]
pub struct OfMod {
    /// Where the files of `textures` are that need a new place in the game.
    pub copies: BTreeMap<String, PathBuf>,
    /// Its files for the people who have it already. They stay where they are.
    worn: Textures,
    /// The people who have this skin already, without us.
    now: HashSet<(Option<bool>, &'static str)>,
}

/// The people that an NPC belongs to. Several if the game picks one of them.
pub type People = HashSet<(bool, &'static str)>;

impl Skin {
    fn new(name: String, textures: Textures) -> Self {
        Self {
            name,
            people: all_people(textures.keys()),
            textures,
            of_mod: None,
        }
    }

    /// Whether all people of this sex wear it already.
    pub fn is_now(&self, sex: Sex) -> bool {
        let of = Some(sex == Sex::Female);
        let of_mod = self.of_mod.as_ref();
        let mut people = self.people.iter().filter(|(sex, _)| *sex == of);
        of_mod.is_some_and(|skin| people.all(|people| skin.now.contains(people)))
    }

    /// Whose skin it is, as in the kinds.
    pub fn whose(&self) -> &'static str {
        let is_for = |of: &str| self.people.iter().any(|(_, people)| *people == of);
        let of = [
            ("", "people"),
            ("khajiit", "khajiit"),
            ("argonian", "argonians"),
        ];
        let mut of = of.into_iter().filter(|(of, _)| is_for(of));
        of.next().map_or("vampires", |(_, name)| name)
    }

    pub fn sexes(&self) -> Vec<Sex> {
        let sexes = [(Sex::Female, true), (Sex::Male, false)].into_iter();
        let is_for = |female| {
            self.people
                .iter()
                .any(|(of, _)| of.is_none_or(|of| of == female))
        };
        let sexes = sexes.filter(|(_, female)| is_for(*female));
        sexes.map(|(sex, _)| sex).collect()
    }

    /// The colours of the face for the first of its sexes, else of the hands, else of the body: the
    /// path in the game, and where the file is if it is not there yet.
    pub fn shown(&self) -> Option<(&str, Option<&PathBuf>)> {
        let female = *self.sexes().first()? == Sex::Female;
        let of_mod = self.of_mod.as_ref();
        let worn = of_mod.into_iter().flat_map(|skin| &skin.worn);
        let all = self.textures.iter().chain(worn);
        let all = all.filter(|(place, _)| is_female(place).is_none_or(|of| of == female));
        // The folders of single races have longer names than the one for all people.
        let find = |part| {
            let all = all
                .clone()
                .filter(|(place, _)| part_of(place) == (part, ""));
            all.min_by_key(|(place, _)| place.len())
        };
        let (_, path) = ["head", "hands", "body"].into_iter().find_map(find)?;
        Some((path, of_mod.and_then(|skin| skin.copies.get(path))))
    }

    /// Where its files are now.
    // shortcut: without those in an archive, so such a skin seems smaller. Nearly all skins are loose files.
    pub fn files(&self, files: &Files) -> BTreeSet<PathBuf> {
        let worn = self.of_mod.iter().flat_map(|skin| &skin.worn);
        let copy = |path: &String| self.of_mod.as_ref()?.copies.get(path).cloned();
        let all = self.textures.iter().chain(worn);
        all.filter_map(|(_, path)| copy(path).or_else(|| files.data.find(path)))
            .collect()
    }

    /// Whether it has something for one of them.
    pub fn is_for(&self, people: &People) -> bool {
        let has = |sex, of: &'static str| self.people.contains(&(sex, of));
        people
            .iter()
            .any(|(female, of)| has(Some(*female), of) || has(None, of))
    }
}

/// In bytes. A texture needs as much graphics memory as its file is large.
pub fn size(all: &BTreeSet<PathBuf>) -> u64 {
    let sizes = all.iter().filter_map(|file| fs::metadata(file).ok());
    sizes.map(|about| about.len()).sum()
}

pub fn people_of(game: &Game, npc: &Npc) -> People {
    let all = game.sources(npc, Part::Traits).into_iter();
    all.map(|from| {
        let race = from.race.and_then(|id| game.race(id));
        let race = race.map_or("", |race| &race.editor_id);
        let is_vampire = race.to_lowercase().contains(VAMPIRE);
        let of = Some(people(race)).filter(|of| !of.is_empty() || !is_vampire);
        (from.female, of.unwrap_or(VAMPIRE))
    })
    .collect()
}

/// These have a skin of their own. All others count as people with that of a Nord.
// shortcut: goes by the name of the race, so a race of a mod with a skin of its own can get a pack
// that has nothing for it and then stays as it is. Better: the textures of the race in its plugin.
fn people(name: &str) -> &'static str {
    let name = name.to_lowercase();
    let mut own = ["argonian", "khajiit"].into_iter();
    own.find(|own| name.contains(own)).unwrap_or("")
}

fn is_female(place: &str) -> Option<bool> {
    let female = place.contains("female");
    (female || place.contains("male")).then_some(female)
}

fn people_at(place: &str) -> (Option<bool>, &'static str) {
    (is_female(place), people(place))
}

/// Whom these files are for. Vampires have the skin of the others, but the colors of their head are
/// a file of its own. Without it their neck would show.
fn all_people<'a>(
    places: impl Iterator<Item = &'a String> + Clone,
) -> HashSet<(Option<bool>, &'static str)> {
    let mut people: HashSet<_> = places.clone().map(|place| people_at(place)).collect();
    for sex in [Some(true), Some(false), None] {
        let of_sex = places.clone().filter(|place| people_at(place) == (sex, ""));
        let has = |head| of_sex.clone().any(|place| place.ends_with(head));
        if people.contains(&(sex, "")) && (has("headvampire.dds") || !has("head.dds")) {
            people.insert((sex, VAMPIRE));
        }
    }
    people
}

/// `packs` are the folders in `textures\OSkin`, and `mods` names the skins of single mods.
pub fn read(files: &Files, packs: &[String], mods: Option<&Path>) -> io::Result<Vec<Skin>> {
    let mut all = Vec::new();
    for pack in packs {
        let link = Link {
            folders: vec![format!("textures\\OSkin\\{pack}")],
            ..Link::default()
        };
        add(&mut all, pack, link.textures(files)?);
    }
    for (name, about) in others::skin_packs(&files.data)? {
        add(&mut all, &name, Link::read(&about).textures(files)?);
    }
    let packs = all.len();
    for (name, about) in others::skin_mixes(&files.data)? {
        let textures = mix(&about, &all[..packs]);
        add(&mut all, &name, textures);
    }
    // It chooses the skins itself, and does not know these.
    if let Some(list) = mods.filter(|_| !files.has("SKSE\\Plugins\\OSkin.dll")) {
        for skin in of_mods(&fs::read_to_string(list)?)? {
            if find(&all, &skin.name).is_none() {
                all.push(skin);
            }
        }
    }
    Ok(all)
}

/// A line for each file: the mod, the path in Data, and where it is, or nothing if Data has it.
fn of_mods(list: &str) -> io::Result<Vec<Skin>> {
    let mut mods: Vec<(&str, BTreeMap<String, Option<PathBuf>>)> = Vec::new();
    for line in list.lines() {
        let mut fields = line.split('\t');
        let (Some(name), Some(path), Some(from)) = (fields.next(), fields.next(), fields.next())
        else {
            return Err(io::ErrorKind::InvalidData.into());
        };
        let path = clean(path);
        if path.ends_with(".dds") && !childish(&path) {
            if mods.last().is_none_or(|(last, _)| *last != name) {
                mods.push((name, BTreeMap::new()));
            }
            let (_, files) = mods.last_mut().expect("it was just added");
            let from = (!from.is_empty()).then(|| from.into());
            files.insert(place_of(&path).to_owned(), from);
        }
    }
    let mut folders = BTreeSet::new();
    let mut all = Vec::new();
    for (name, mut files) in mods {
        keep_whole(&mut files);
        // Whose body is the one in Data, these have it with all that the user has put on top.
        let is_body = |place: &str| part_of(place) == ("body", "");
        let bodies = files.iter().filter(|(place, _)| is_body(place));
        let bodies = bodies.filter(|(_, from)| from.is_none());
        let bodies: Vec<_> = bodies.map(|(place, _)| place).collect();
        let now = all_people(bodies.iter().copied());
        let people = all_people(files.keys());
        if people.is_empty() {
            continue;
        }
        let plain = |c: char| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        };
        let mut folder: String = name.chars().take(60).map(plain).collect();
        while !folders.insert(folder.clone()) {
            folder.push('_');
        }
        let (mut textures, mut copies) = (Textures::new(), BTreeMap::new());
        let in_game = |place: &str| format!("textures\\actors\\character\\{place}");
        let worn = files.extract_if(.., |place, _| now.contains(&people_at(place)));
        let worn = worn
            .map(|(place, _)| (place.clone(), in_game(&place)))
            .collect();
        for (place, from) in files {
            let path = match from {
                Some(from) => {
                    let path = format!("textures\\atrium looks\\{folder}\\{place}");
                    copies.insert(path.clone(), from);
                    path
                }
                None => in_game(&place),
            };
            textures.insert(place, path);
        }
        complete(&mut textures);
        all.push(Skin {
            name: name.to_owned(),
            textures,
            people,
            of_mod: Some(OfMod { copies, worn, now }),
        });
    }
    Ok(all)
}

/// Leaves what has body, hands and head, so that nobody gets parts of two skins. The same for each
/// of the other kinds of textures.
fn keep_whole(files: &mut BTreeMap<String, Option<PathBuf>>) {
    let known: HashSet<_> = files.keys().map(|place| people_at(place)).collect();
    for people in known {
        for kind in ["", "_msn", "_sk", "_s"] {
            let is_whole = ["body", "hands", "head"].iter().all(|part| {
                let mut places = files.keys().filter(|place| people_at(place) == people);
                places.any(|place| part_of(place) == (part, kind))
            });
            files.retain(|place, _| {
                let is_of_it = kind.is_empty() || part_of(place).1 == kind;
                is_whole || people_at(place) != people || !is_of_it
            });
        }
    }
}

/// Which part of somebody a texture is for, if it is one of the three that all have, and its kind.
fn part_of(place: &str) -> (&'static str, &'static str) {
    let name = place.trim_end_matches(".dds");
    let mut kinds = ["_msn", "_sk", "_s"].into_iter();
    let kind = kinds.find(|kind| name.ends_with(kind)).unwrap_or("");
    let name = name.strip_suffix(kind).unwrap_or(name);
    let name = name.trim_end_matches(|c: char| c.is_ascii_digit());
    let name = name.trim_end_matches('_');
    let mut parts = ["body", "hands", "head"].into_iter();
    let part = parts.find(|part| name.ends_with(part));
    (part.unwrap_or(""), kind)
}

/// If two have the same name, the first counts.
fn add(all: &mut Vec<Skin>, name: &str, textures: Textures) {
    if !textures.is_empty() && !name.trim().is_empty() && find(all, name).is_none() {
        all.push(Skin::new(name.to_owned(), textures));
    }
}

pub fn find<'a>(all: &'a [Skin], name: &str) -> Option<&'a Skin> {
    all.iter().find(|skin| skin.name.eq_ignore_ascii_case(name))
}

/// Folders that together are one pack.
#[derive(Default)]
struct Link {
    folders: Vec<String>,
    /// Where its files belong, if their own folders do not say it.
    key_folder: String,
    /// A word that the names of the files have more than those of the game.
    variant: String,
    /// New names for single files.
    keys: BTreeMap<String, String>,
}

impl Link {
    fn read(about: &Value) -> Self {
        let text = |value: &Value| clean(value.as_str().unwrap_or_default());
        let folders = match &about["folder"] {
            Value::Array(all) => all.iter().map(text).collect(),
            one => vec![text(one)],
        };
        let folders = folders.into_iter().filter(|folder| !folder.is_empty());
        let keys = about["keys"].as_object().into_iter().flatten();
        Self {
            folders: folders.map(|folder| below("textures", &folder)).collect(),
            key_folder: text(&about["keyFolder"]),
            variant: text(&about["variant"]),
            keys: keys.map(|(old, new)| (clean(old), text(new))).collect(),
        }
    }

    /// Where a file belongs, and whether it has another name there.
    fn place(&self, file: &str) -> (String, bool) {
        if let Some(new) = self.keys.get(file) {
            return (new.clone(), true);
        }
        let (folder, name) = file.rsplit_once('\\').unwrap_or(("", file));
        let mut place = file.to_owned();
        let is_other = !self.variant.is_empty() && name.contains(&self.variant);
        if is_other {
            place = format!("{folder}\\{}", name.replace(&self.variant, ""));
            place = place.trim_start_matches('\\').to_owned();
        }
        if self.key_folder.is_empty() {
            return (place_of(&place).to_owned(), is_other);
        }
        (format!("{}\\{place}", self.key_folder), is_other)
    }

    fn textures(&self, files: &Files) -> io::Result<Textures> {
        let mut found = Vec::new();
        for (number, folder) in self.folders.iter().enumerate() {
            let start = format!("{}\\", folder.to_lowercase());
            let in_archives = files.archives.keys();
            let in_archives = in_archives.filter(|file| file.starts_with(&start));
            let mut paths: Vec<_> = in_archives.cloned().collect();
            for (file, _) in files.data.files_below(folder)? {
                let path = start.clone() + &file.to_lowercase().replace('/', "\\");
                if !paths.contains(&path) {
                    paths.push(path);
                }
            }
            for path in paths {
                if path.ends_with(".dds") && !path.contains(char::is_control) && !childish(&path) {
                    let (place, is_other) = self.place(&path[start.len()..]);
                    let depth = path.matches('\\').count();
                    found.push((!is_other, number, depth, path, place));
                }
            }
        }
        // The first one for a place wins.
        found.sort();
        let mut skin = Textures::new();
        let mut sources = HashMap::new();
        for (same, number, _, path, place) in found {
            // Steps from somewhere else are of another skin.
            if let Some((start, end, _)) = step(&place) {
                let source = sources.entry((start.to_owned(), end.to_owned()));
                if *source.or_insert((same, number)) != (same, number) {
                    continue;
                }
            }
            skin.entry(place).or_insert(path);
        }
        complete(&mut skin);
        Ok(skin)
    }
}

fn complete(skin: &mut Textures) {
    fill_steps(skin);
    for sex in ["female", "male"] {
        share(skin, sex);
    }
}

/// A skin can have a file for each step from slim to heavy: `femalebody_7_msn.dds` is the seventh
/// of `femalebody_1_msn.dds`. What comes before the number, what comes after it, and the number.
fn step(place: &str) -> Option<(&str, &str, usize)> {
    let name = place.rfind('\\').map_or(0, |at| at + 1);
    for (at, _) in place[name..].match_indices('_') {
        let (start, rest) = place.split_at(name + at + 1);
        let (number, end) = rest.split_at(rest.find(|c: char| !c.is_ascii_digit())?);
        if !number.is_empty() && end.starts_with(['_', '.']) {
            let number = number.parse().ok()?;
            return (1..=MOST_STEPS)
                .contains(&number)
                .then_some((start, end, number));
        }
    }
    None
}

/// Whether a skin has this file, or another step of it.
fn has(skin: &Textures, place: &str) -> bool {
    let first = step(place).map(|(start, end, _)| format!("{start}1{end}"));
    skin.contains_key(place) || first.is_some_and(|first| skin.contains_key(&first))
}

/// A step that is not there takes the file of the one below, and the lowest the first that is.
fn fill_steps(skin: &mut Textures) {
    let mut all: BTreeMap<_, BTreeMap<_, _>> = BTreeMap::new();
    for (place, path) in skin.iter() {
        if let Some((start, end, number)) = step(place) {
            let steps = all.entry((start.to_owned(), end.to_owned())).or_default();
            steps.insert(number, path.clone());
        }
    }
    for ((start, end), steps) in all {
        let mut path = &steps[steps.keys().next().unwrap()];
        for number in 1..=*steps.keys().next_back().unwrap() {
            path = steps.get(&number).unwrap_or(path);
            skin.insert(format!("{start}{number}{end}"), path.clone());
        }
    }
}

/// Gives the files for all people to each race with the same mesh.
fn share(skin: &mut Textures, sex: &str) {
    let own = format!("{sex}\\");
    let shared: Vec<_> = skin
        .iter()
        .filter_map(|(place, path)| Some((place.strip_prefix(&own)?, path)))
        .map(|(file, path)| (file.to_owned(), path.clone()))
        .collect();
    let mut more = Textures::new();
    for (file, path) in shared {
        let races = SHARED.iter().map(|race| format!("{race}{sex}"));
        for race in races.chain([format!("{sex}orc")]) {
            // Only the head of orcs has a name of its own.
            if race.contains("orc") && file == format!("{sex}head_msn.dds") {
                more.insert(format!("{race}\\{sex}headorc_msn.dds"), path.clone());
            }
            more.insert(format!("{race}\\{file}"), path.clone());
        }
    }
    more.retain(|place, _| !has(skin, place));
    skin.extend(more);
}

/// Each part comes from the pack that the mix names for it, else from its base.
fn mix(about: &Value, packs: &[Skin]) -> Textures {
    let of_game = texts(&about["defaultSkin"]);
    let pack = |part: &str| find(packs, about[part].as_str()?);
    let named = about.as_object().into_iter().flatten();
    let named = named.filter_map(|(part, _)| pack(part));
    let places: BTreeSet<_> = named.flat_map(|pack| pack.textures.keys()).collect();
    let mut mix = Textures::new();
    for place in places {
        for part in parts(place) {
            if of_game.iter().any(|kept| kept == part) {
                break;
            }
            if let Some(pack) = pack(part).filter(|pack| has(&pack.textures, place)) {
                let path = pack.textures.get(place);
                mix.extend(path.map(|path| (place.clone(), path.clone())));
                break;
            }
        }
    }
    mix
}

/// The parts of a mix that can have this file. The first that has it wins.
fn parts(place: &str) -> Vec<&'static str> {
    if place.starts_with("mouth\\") {
        return vec!["teeth", "base"];
    }
    let name = place.trim_end_matches(".dds");
    let ends = [
        ("_msn", "normal"),
        ("_sk", "subsurface"),
        ("_s", "specular"),
    ];
    let mut ends = ends.iter().filter(|(end, _)| name.ends_with(end));
    let map = ends.next().map_or("diffuse", |(_, map)| map);
    let is_detail = name.ends_with("detailmap");
    let mut parts = Vec::new();
    if is_detail
        || name
            .rsplit('\\')
            .next()
            .is_some_and(|name| name.contains("head"))
    {
        parts.extend((map == "normal").then_some("headNormal"));
        parts.push("head");
    }
    parts.extend((!is_detail).then_some(map));
    parts.push("base");
    parts
}

/// A path as the game has it.
fn clean(path: &str) -> String {
    let path = path.to_lowercase().replace('/', "\\");
    path.trim_matches('\\').to_owned()
}

/// Some packs keep the folders that their files had in another mod.
fn place_of(file: &str) -> &str {
    let from = file
        .find("textures\\")
        .filter(|at| *at == 0 || file[..*at].ends_with('\\'));
    let file = from.map_or(file, |at| &file[at + "textures\\".len()..]);
    file.strip_prefix("actors\\character\\").unwrap_or(file)
}
