//! Rules for which NPC wears what. The program `atrium-clothing` turns them into files for Spell
//! Perk Item Distributor. It is not a part of Atrium. Without it, the page for that is not there.
use crate::{
    health::winner,
    helper::Helper,
    library, looks,
    outfits::{self, Kept},
    people::People,
    plugins::{self, Line},
    preview::{data_path, digest, Analysis},
    read_rows,
    runs::{made_from, Places, MADE},
    unpack,
    update::OWN,
    Failure, Inspect, Result, Row, Store, Target,
};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    fmt::Write,
    fs, iter,
    path::{Path, PathBuf},
    process::Command,
    thread,
    time::Duration,
};
use tempfile::TempDir;

pub(crate) const PROGRAM: Helper = Helper {
    file: "atrium-clothing",
    called: "The program for clothing",
    code: "CLOTHING",
};
const MISSING: Failure = Failure::new(
    "NO_CLOTHING_PROGRAM",
    "The program for the clothing of NPCs is not beside Atrium.",
);
const NO_DISTRIBUTOR: Failure = Failure::new(
    "NO_DISTRIBUTOR",
    "Spell Perk Item Distributor is not in the game folder. It dresses the NPCs, so turn its mod on in this profile and deploy.",
);
/// Usually it takes a few seconds, but a slow drive with thousands of plugins needs more.
const PATIENCE: Duration = Duration::from_secs(120);
pub(crate) const SUBJECT: &str = "Clothing";
/// The rules, in the mod with the clothing. So a copy of a profile has them too.
pub(crate) const LIST: &str = "Atrium clothing.json";
/// The files that are not deployed yet.
pub(crate) const OVER: &str = "over.txt";
/// What the user says about people.
const TAGS: &str = "tags.json";
/// Pictures of clothes and tattoos, in the library. Each has a name of its own that never means another one.
const PICTURES: &str = "pictures";
/// More of them than a window ever shows at once. They need about 100 MB.
const MOST_PICTURES: usize = if cfg!(test) { 9 } else { 6000 };
const DISTRIBUTOR: &str = "SKSE/Plugins/po3_SpellPerkItemDistributor.dll";
/// It fills the shops.
const PATCHER: &str = "SKSE/Plugins/SkyPatcher.dll";
/// It writes this in the game, new at each start.
const LOG: &str = "po3_SpellPerkItemDistributor.log";

/// The rules of the user, from top to bottom, and what they say about the clothes of single mods.
/// Only the program knows what else is in them.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Rules {
    rules: Vec<Value>,
    #[serde(default)]
    clothes: BTreeMap<String, Value>,
    /// Mods whose clothes all others get too, although some people wear them already.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    also: Vec<String>,
    /// Only clothes that cover more of the body than they leave bare.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    covered: bool,
    /// Merchants sell what people wear.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    sold: bool,
    /// How many women and men wear which types of clothes, for those whom no rule is about.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    general: Option<Value>,
    /// How often the user wanted something else for one person.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    turns: BTreeMap<String, usize>,
    /// The record of the profile, only for the program and in the list.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    people: Option<People>,
}

impl Rules {
    fn with(&self, people: &People) -> Self {
        Self {
            people: Some(people.clone()),
            ..self.clone()
        }
    }
}

#[derive(Debug, Serialize)]
pub struct Clothing {
    /// What is deployed is not what the rules give now.
    needed: bool,
    /// Whether the mod that dresses the NPCs is there.
    distributor: bool,
    /// Whether the one that can fill the shops is there.
    patcher: bool,
    #[serde(flatten)]
    choices: Choices,
    /// None without rules.
    plan: Option<Plan>,
    /// The rules that the clothing in the profile was made with.
    saved: Option<Rules>,
    people: People,
    /// Where "Undo changes" takes `people` back to, if they changed since then.
    people_before: Option<People>,
    /// What was saved before, the newest first.
    earlier: Vec<Earlier<Rules>>,
}

/// A list of rules in a version of a mod that Atrium made of them.
#[derive(Debug, Serialize)]
pub struct Earlier<T> {
    /// When it was saved, in milliseconds.
    at: i64,
    rules: T,
}
/// How many of them the window offers.
const EARLIER: usize = 10;
#[derive(Debug, Deserialize, Serialize)]
struct Choices {
    /// Rules that dress everybody.
    everyone: Vec<Value>,
    /// All types of clothes, with their names.
    types: Value,
    groups: Vec<Value>,
    #[serde(default)]
    towns: Vec<Value>,
    mods: Vec<Value>,
    /// Files of mods for SPID that dress nobody, because their clothes are not there.
    #[serde(default)]
    idle: Vec<Value>,
    /// All adults, also those whom no rule is about.
    npcs: Vec<Adult>,
}
#[derive(Debug, Deserialize, Serialize)]
struct Adult {
    #[serde(flatten)]
    who: Who,
    /// The outfit that they wear without any rules.
    #[serde(default)]
    wears: Option<String>,
    /// What they are, like `cook`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    tags: Vec<String>,
    /// The game makes others from this one, and nobody meets it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    placeholder: bool,
}
#[derive(Debug, Deserialize, Serialize)]
struct Plan {
    problems: Vec<String>,
    /// The plugins that the rules name and that are not active, with the names of those rules.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    gone: Vec<Value>,
    npcs: Vec<Dressed>,
    not: Vec<NotDressed>,
    /// How many of a group change without being in `npcs`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    as_picked: BTreeMap<String, usize>,
    /// What stays away because it covers too little.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    bare: Vec<Value>,
    /// How many people wear each type because of `general` in the rules.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    general: Option<Value>,
    /// How many shops sell some of it, if the user wants that.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    shops: Option<usize>,
    /// Each piece of what somebody gets, by the ID of the outfit.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    looks: BTreeMap<String, Vec<Value>>,
    /// Who gets something else than from the files in the game, and the outfit that they had from
    /// those. None if there are no such files.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    changes: Option<BTreeMap<String, Option<String>>>,
}
#[derive(Debug, Deserialize, Serialize)]
struct Dressed {
    #[serde(flatten)]
    who: Who,
    rule: String,
    /// "outfit" or "piece", which goes on top of what they wear.
    #[serde(default)]
    what: String,
    gets: Named,
    /// The game makes several people of this one, and some of them wear one of these instead.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    or: Vec<Named>,
    /// Shields and weapons of the old outfit.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    keeps: Vec<Named>,
    /// The rule has something else for this one too.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    more: bool,
}
#[derive(Debug, Deserialize, Serialize)]
struct Who {
    id: String,
    /// Of the same person, for a battle and so on.
    #[serde(default)]
    other_records: Vec<String>,
    name: String,
    /// None if the game decides it.
    #[serde(default)]
    woman: Option<bool>,
    /// The first group that they are in, also if a rule names them.
    #[serde(default)]
    group: Option<String>,
    /// Where they live, if a rule for that is about them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    town: Option<String>,
}
#[derive(Debug, Deserialize, Serialize)]
struct Named {
    id: String,
    name: String,
    /// Only of an outfit that the program made, because no other plugin has it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pieces: Vec<String>,
}
#[derive(Debug, Deserialize, Serialize)]
struct NotDressed {
    #[serde(flatten)]
    who: Who,
    rule: String,
    why: String,
}

/// Mods whose clothes somebody wears for the first time.
#[derive(Debug, Serialize)]
pub struct News {
    mods: BTreeSet<String>,
    /// How many people wear something of them.
    people: usize,
}

/// What clothes look like, without anybody in them.
#[derive(Debug, Deserialize, Serialize)]
pub struct Picture {
    id: String,
    /// The program says the names of files. The window gets what is in them.
    men: Option<String>,
    women: Option<String>,
    /// Why there is none, or only one for men or for women.
    why: Option<String>,
}

/// What the program looks at in Data: plugins with their names, which meshes there are, who dresses
/// people already, and what fits the body. It also looks at the colours of pieces that it combines,
/// but another texture alone is no reason to do all of it again.
pub(crate) fn reads(key: &str) -> bool {
    let kind = key.rsplit_once('.').map_or("", |(_, kind)| kind);
    match key.split_once('/') {
        None => {
            ["esp", "esm", "esl", "bsa"].contains(&kind)
                || key.ends_with("_distr.ini")
                || key == outfits::LIST.to_lowercase()
        }
        Some(("meshes", _)) => kind == "nif",
        Some(("strings", _)) => true,
        Some(_) => {
            [DISTRIBUTOR, PATCHER]
                .iter()
                .any(|dll| dll.to_lowercase() == key)
                || key.starts_with("skse/plugins/skypatcher/npc/")
        }
    }
}

pub(crate) type Files = BTreeMap<String, (String, PathBuf, String, bool)>;

impl Choices {
    /// The program calls a mod by its plugin. The window shows the name that it has in Atrium, and
    /// the plugin too if the mod has several of them.
    fn name_mods(&mut self, analysis: &Analysis, names: &HashMap<String, String>) {
        let files = analysis.files.iter();
        let files: HashMap<_, _> = files.map(|file| (&*file.key, file)).collect();
        let name_of = |one: &Value| {
            let (_, key) = data_path(one["name"].as_str()?)?;
            names.get(&winner(files.get(&*key)?).variant_id)
        };
        let named: Vec<_> = self.mods.iter().map(name_of).collect();
        for (one, name) in self.mods.iter_mut().zip(&named) {
            let Some(name) = name else { continue };
            let count = named.iter().flatten().filter(|other| *other == name);
            one["title"] = if count.count() > 1 {
                let plugin = Path::new(one["name"].as_str().unwrap_or_default());
                let plugin = plugin.file_stem().unwrap_or_default().to_string_lossy();
                format!("{name} ({plugin})").into()
            } else {
                (*name).clone().into()
            };
        }
        for one in &mut self.idle {
            if let Some(name) = name_of(one) {
                one["title"] = (*name).clone().into();
            }
        }
    }
}

impl Store {
    /// What the rules do with the mods that are deployed, and what they can name.
    pub(crate) fn clothing(
        &mut self,
        program: Option<PathBuf>,
        target: &Target,
        rules: &Rules,
    ) -> Result<Clothing> {
        let people = self.people(&target.id)?;
        let rules = &rules.with(&people);
        let ready = self.ready_for(&PROGRAM, program.ok_or(MISSING)?, target, false)?;
        let (choices, written) = thread::scope(|scope| {
            let written = scope.spawn(|| ready.write(rules));
            let choices = ready.ask(ready.command("choices"));
            (choices, written.join())
        });
        let (mut plan, files) = written.unwrap_or_else(|panic| std::panic::resume_unwind(panic))?;
        if let Some(plan) = &mut plan {
            self.find_idle(&target.id, &mut plan.gone)?;
        }
        let (needed, saved) = self.compare_made(target, SUBJECT, files, LIST)?;
        let saved = saved.map(|rules: Rules| Rules {
            people: None,
            ..rules
        });
        let mut choices: Choices = PROGRAM.parse(&choices?)?;
        choices.name_mods(&ready.analysis, &self.mod_names()?);
        self.find_idle(&target.id, &mut choices.idle)?;
        Ok(Clothing {
            needed,
            distributor: ready.has(DISTRIBUTOR)?,
            patcher: ready.has(PATCHER)?,
            choices,
            plan,
            saved,
            people_before: self.people_before(&target.id, SUBJECT)?,
            people,
            earlier: self.earlier_lists(SUBJECT, LIST, |rules: &mut Rules| rules.people = None)?,
        })
    }

    /// Which mod in the library has each of the missing plugins, and if it is on. `null` for one that
    /// is not in this profile.
    fn find_idle(&self, profile: &str, idle: &mut [Value]) -> Result<()> {
        let needs = |one: &Value| -> Vec<String> {
            let needs = one["needs"].as_array().into_iter().flatten();
            needs
                .filter_map(|name| Some(name.as_str()?.to_lowercase()))
                .collect()
        };
        let all: Vec<_> = idle.iter().flat_map(needs).collect();
        if all.is_empty() {
            return Ok(());
        }
        // The one that is on comes last, so it stays.
        let sql = "SELECT f.path_key,v.name,p.enabled FROM variant_files f
                   JOIN variants v ON v.id=f.variant_id
                   LEFT JOIN profile_mods p ON p.variant_id=v.id AND p.profile_id=?1
                   WHERE f.path_key IN (SELECT value FROM json_each(?2)
                                        UNION SELECT 'data/'||value FROM json_each(?2))
                   ORDER BY p.enabled IS NOT NULL,p.enabled,v.name DESC";
        let mut find = self.0.prepare(sql)?;
        let all = json!(all).to_string();
        let all = find.query_map([profile, &all], |r| {
            let (key, name, on): (String, String, Option<bool>) = (r.get(0)?, r.get(1)?, r.get(2)?);
            let key = key.strip_prefix("data/").unwrap_or(&key).to_owned();
            Ok((key, json!({ "name": name, "on": on })))
        })?;
        let all = all.collect::<rusqlite::Result<HashMap<_, _>>>()?;
        for one in idle {
            let found = needs(one).into_iter().map(|name| all.get(&name).cloned());
            one["found"] = json!(found.collect::<Vec<_>>());
        }
        Ok(())
    }

    /// Pictures of outfits, of pieces, or of pieces that somebody has on together, which have a `|`
    /// in between.
    pub(crate) fn clothing_pictures(
        &mut self,
        program: Option<PathBuf>,
        target: &Target,
        things: &[String],
    ) -> Result<Vec<Picture>> {
        let ready = self.ready_for(&PROGRAM, program.ok_or(MISSING)?, target, false)?;
        let folder = self.pictures()?;
        let list = ready.folder.path().join("things.txt");
        fs::write(&list, things.join("\n"))?;
        let mut command = ready.command("picture");
        command.arg(format!("@{}", list.display())).arg(&folder);
        let mut all: Vec<Picture> = ready.parse(&ready.ask(command)?)?;
        for picture in &mut all {
            for file in [&mut picture.men, &mut picture.women].into_iter().flatten() {
                *file = in_window(&folder.join(&*file))?;
            }
        }
        Ok(all)
    }

    /// The shapes and textures of one of the things that can have a picture, or why there are none.
    /// `file` counts instead of the mesh, if the thing is one.
    pub(crate) fn clothing_model(
        &mut self,
        program: Option<PathBuf>,
        target: &Target,
        thing: &str,
        woman: bool,
        file: Option<&Path>,
    ) -> Result<Value> {
        let ready = self.ready_for(&PROGRAM, program.ok_or(MISSING)?, target, false)?;
        if let Some(file) = file {
            let list = ready.folder.path().join(OVER);
            let mut all = fs::read_to_string(&list)?;
            let _ = writeln!(all, "{thing}_1.nif\t{}", file.display());
            fs::write(list, all)?;
        }
        let mut command = ready.command("model");
        command.arg(if woman { "women" } else { "men" }).arg(thing);
        ready.parse(&ready.ask(command)?)
    }

    /// Where the pictures of clothes and tattoos are.
    pub(crate) fn pictures(&self) -> Result<PathBuf> {
        let folder = self.1.join(PICTURES);
        // shortcut: this forgets all of them, also new ones. Drop the oldest if that is ever slow.
        if fs::read_dir(&folder).is_ok_and(|all| all.count() > MOST_PICTURES) {
            fs::remove_dir_all(&folder)?;
        }
        Ok(folder)
    }

    /// Whether these files are not the ones in the mod with this subject that is on, and the rules
    /// that this mod was made with.
    pub(crate) fn compare_made<T: serde::de::DeserializeOwned>(
        &self,
        target: &Target,
        subject: &str,
        files: Files,
        list: &str,
    ) -> Result<(bool, Option<T>)> {
        let rows = read_rows(&self.0, &target.id)?;
        let last = self.last_made(&rows, subject)?;
        let mut deployed = BTreeMap::new();
        if let Some((_, row)) = last.filter(|(_, row)| row.enabled) {
            let sql = "SELECT path_key,digest FROM variant_files WHERE variant_id=?1";
            let mut find = self.0.prepare(sql)?;
            let all = find.query_map([row.variant_id], |r| Ok((r.get(0)?, r.get(1)?)))?;
            deployed = all.collect::<rusqlite::Result<BTreeMap<String, String>>>()?;
        }
        let blobs = self.1.join("blobs");
        let digest = |file: &PathBuf| match file.strip_prefix(&blobs) {
            // There the name says it, and textures are large.
            Ok(name) => Some(name.to_string_lossy().into_owned()),
            Err(_) => digest(file),
        };
        let new = files.into_iter();
        let new = new.map(|(key, (_, file, ..))| (key, digest(&file).unwrap_or_default()));
        let needed = new.collect::<BTreeMap<_, _>>() != deployed;
        Ok((needed, self.made_list(&rows, subject, list)?))
    }

    /// The lists in all versions of the mod with this subject, each only once. `trim` takes out what
    /// belongs to one profile. Each save makes a version, so nobody has to think of it before.
    /// shortcut: nothing says which profile made one, so those of all profiles are here.
    pub(crate) fn earlier_lists<T: serde::de::DeserializeOwned + Serialize>(
        &self,
        subject: &str,
        list: &str,
        trim: impl Fn(&mut T),
    ) -> Result<Vec<Earlier<T>>> {
        let sql = "SELECT a.added,f.digest FROM archives a JOIN variant_files f USING(variant_id)
                   WHERE a.filename=?1 AND f.path_key=?2 AND a.variant_id LIKE ?3||'%'
                   AND a.added IS NOT NULL ORDER BY a.added DESC,a.rowid DESC";
        let mut find = self.0.prepare(sql)?;
        let key = data_path(list).map(|(_, key)| key);
        let mut rows = find.query(params![made_from(subject), key, MADE])?;
        let (mut all, mut known) = (Vec::new(), Vec::new());
        while let Some(row) = rows.next()?.filter(|_| all.len() < EARLIER) {
            let (at, digest): (i64, String) = (row.get(0)?, row.get(1)?);
            let text = fs::read(self.1.join("blobs").join(digest)).ok();
            let rules = text.and_then(|text| serde_json::from_slice(&text).ok());
            let Some(mut rules) = rules else { continue };
            trim(&mut rules);
            // The files can be others although the user changed nothing.
            let same = serde_json::to_value(&rules).unwrap_or_default();
            if !known.contains(&same) {
                known.push(same);
                all.push(Earlier { at, rules });
            }
        }
        Ok(all)
    }

    /// The list of rules in the mod with this subject, if it is on.
    pub(crate) fn made_list<T: serde::de::DeserializeOwned>(
        &self,
        rows: &[Row],
        subject: &str,
        list: &str,
    ) -> Result<Option<T>> {
        let last = self.last_made(rows, subject)?;
        let Some((_, row)) = last.filter(|(_, row)| row.enabled) else {
            return Ok(None);
        };
        let key = data_path(list).map(|(_, key)| key);
        let sql = "SELECT digest FROM variant_files WHERE variant_id=?1 AND path_key=?2";
        let args = params![row.variant_id, key];
        let digest: Option<String> = self.0.query_row(sql, args, |r| r.get(0)).optional()?;
        let text = digest.and_then(|digest| fs::read(self.1.join("blobs").join(digest)).ok());
        Ok(text.and_then(|text| serde_json::from_slice(&text).ok()))
    }

    /// Makes a mod of the files for these rules and turns it on in the profile, in place of the
    /// last one. If nobody gets anything, the caller has to turn that one off.
    pub(crate) fn keep_clothing(
        &mut self,
        program: Option<PathBuf>,
        target: &Target,
        rules: &Rules,
        progress: &mut unpack::Report<'_>,
    ) -> Result<Kept> {
        let done = self.renew_clothing(program, target, rules, None, progress);
        done.map(|(kept, _)| kept)
    }

    /// The same, and what is new since that version of its mod.
    pub(crate) fn renew_clothing(
        &mut self,
        program: Option<PathBuf>,
        target: &Target,
        rules: &Rules,
        last: Option<&str>,
        progress: &mut unpack::Report<'_>,
    ) -> Result<(Kept, Option<News>)> {
        crate::check(&self.0, target)?;
        let rules = &rules.with(&self.people(&target.id)?);
        let reads = self.sees(&target.id, &OWN[1])?;
        let ready = self.ready_for(&PROGRAM, program.ok_or(MISSING)?, target, true)?;
        let (plan, files) = ready.write(rules)?;
        // The list alone needs nobody to read it.
        if files.len() > 1 && !ready.has(DISTRIBUTOR)? {
            return Err(NO_DISTRIBUTOR);
        }
        let news = plan
            .zip(last)
            .map(|(plan, last)| self.news(&ready, &plan, last));
        let news = news.transpose()?.flatten();
        let _guard = library::wait(&self.1, progress)?;
        crate::check(&self.0, target)?;
        let kept = self.keep_files(target, SUBJECT, files, progress)?;
        self.saw(&target.id, &OWN[1], reads.as_deref(), kept.on())?;
        Ok((kept, news))
    }

    /// Which mods the files of the last version do not name. Without any mod if it dressed people,
    /// and this one nobody.
    fn news(&self, ready: &Ready, plan: &Plan, last: &str) -> Result<Option<News>> {
        let sql = "SELECT digest FROM variant_files WHERE variant_id=?1";
        let mut find = self.0.prepare(sql)?;
        let (mut before, mut count) = (String::new(), 0);
        for digest in find.query_map([last], |r| r.get::<_, String>(0))? {
            let bytes = fs::read(self.1.join("blobs").join(digest?))?;
            before += &String::from_utf8_lossy(&bytes);
            count += 1;
        }
        let names = self.mod_names()?;
        let files = &ready.analysis.files;
        let is_new = |plugin: &str| {
            let (_, key) = data_path(plugin).filter(|_| !before.contains(plugin))?;
            let file = files.iter().find(|file| file.key == key)?;
            names.get(&winner(file).variant_id)
        };
        let (mut known, mut mods, mut people) = (HashMap::new(), BTreeSet::new(), HashSet::new());
        for one in &plan.npcs {
            let things = iter::once(&one.gets).chain(&one.or);
            let ids = things.flat_map(|thing| iter::once(&thing.id).chain(&thing.pieces));
            for (_, plugin) in ids.filter_map(|id| id.split_once('~')) {
                if let Some(name) = known.entry(plugin).or_insert_with(|| is_new(plugin)) {
                    mods.insert(name.clone());
                    // Somebody can have several records.
                    people.insert(one.who.other_records.iter().chain([&one.who.id]).min());
                }
            }
        }
        // If nobody gets anything, there is only the list with the choices.
        let is_over = plan.npcs.is_empty() && count > 1;
        let people = people.len();
        Ok((people > 0 || is_over).then_some(News { mods, people }))
    }

    /// What the clothes did when Skyrim ran last, and when that was. None if Spell Perk Item
    /// Distributor was never in the game.
    pub(crate) fn clothing_played(
        &self,
        program: Option<PathBuf>,
        places: &Places,
    ) -> Result<Option<Value>> {
        self.last_game(&PROGRAM, program.ok_or(MISSING), LOG, places)
    }

    /// For a program that reads Data and the load order.
    pub(crate) fn ready_for(
        &mut self,
        helper: &'static Helper,
        program: PathBuf,
        target: &Target,
        change: bool,
    ) -> Result<Ready> {
        let data = self.deployed_data(&target.id, change)?;
        // Only what is deployed counts, so the page does not need to know the latest revision.
        let sql = "SELECT revision FROM profiles WHERE id=?1";
        let revision = self.0.query_row(sql, [&target.id], |r| r.get(0))?;
        let request = Inspect {
            target: Target {
                id: target.id.clone(),
                revision,
            },
            draft: None,
        };
        let analysis = self.inspect(request, None)?.analysis.unwrap_or_default();
        let _guard = library::lock(&self.1)?;
        let folder = tempfile::tempdir()?;
        let order = self.load_order(&target.id, &analysis)?;
        let lines = order.iter().filter(|plugin| !plugin.fixed);
        let lines: Vec<_> = lines.map(Line::from).collect();
        fs::write(folder.path().join("plugins.txt"), plugins::write(&lines))?;
        fs::write(folder.path().join(OVER), self.not_deployed(&analysis)?)?;
        let mut lists = vec![("--over", OVER.into())];
        let mut mods = HashMap::new();
        if helper.file == looks::PROGRAM.file {
            mods = self.mod_names()?;
            let skins = looks::skins(&analysis, &mods, &self.1.join("blobs"));
            fs::write(folder.path().join(looks::SKINS), skins)?;
            lists.push(("--skins", looks::SKINS.into()));
        }
        if helper.file == PROGRAM.file {
            // Reading the textures of hundreds of clothes can take a minute, so it does that once.
            lists.push(("--colours", self.1.join(PICTURES).join("colours.json")));
            let tags = self.people(&target.id)?.tags;
            if !tags.is_empty() {
                let text = serde_json::to_vec(&tags).map_err(|e| PROGRAM.failed(e.to_string()))?;
                fs::write(folder.path().join(TAGS), text)?;
                lists.push(("--tags", TAGS.into()));
            }
        }
        Ok(Ready {
            helper,
            program,
            data,
            folder,
            lists,
            analysis,
            mods,
        })
    }

    /// The files that the next deployment changes, so that a program sees them before that. A line
    /// for each: its path in Data, a tab, and where it is, or nothing if it will be gone.
    fn not_deployed(&self, analysis: &Analysis) -> Result<String> {
        let sql = "SELECT game,path_key,path,digest,original FROM managed_files,deployment";
        let mut find = self.0.prepare(sql)?;
        let mut rows = find.query([])?;
        let mut deployed = HashMap::new();
        while let Some(row) = rows.next()? {
            let (key, path): (String, String) = (row.get(1)?, row.get(2)?);
            // Beside Data are only programs.
            let inside = if row.get(0)? { "data/".len() } else { 0 };
            if inside == 0 || key.starts_with("data/") {
                let file: (_, String, Option<String>) =
                    (path[inside..].to_owned(), row.get(3)?, row.get(4)?);
                deployed.insert(key[inside..].to_owned(), file);
            }
        }
        let [blobs, backups] = ["blobs", "backups"].map(|name| self.1.join(name));
        let mut list = String::new();
        for file in &analysis.files {
            let new = winner(file);
            let old = deployed.remove(&file.key);
            if old.is_none_or(|(_, digest, _)| digest != new.digest) {
                let place = blobs.join(&new.digest);
                let _ = writeln!(list, "{}\t{}", file.path, place.display());
            }
        }
        for (path, _, original) in deployed.into_values() {
            let place = original.map(|digest| backups.join(digest));
            let _ = writeln!(list, "{path}\t{}", place.unwrap_or_default().display());
        }
        Ok(list)
    }
}

/// A picture as the window can show it.
pub(crate) fn in_window(png: &Path) -> Result<String> {
    Ok(format!("data:image/png;base64,{}", base64(&fs::read(png)?)))
}

fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut text = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for three in bytes.chunks(3) {
        let bits = (0..3).fold(0, |bits, at| {
            bits << 8 | usize::from(three.get(at).copied().unwrap_or(0))
        });
        for at in 0..4 {
            text.push(match at <= three.len() {
                true => LETTERS[bits >> (18 - 6 * at) & 63].into(),
                false => '=',
            });
        }
    }
    text
}

pub(crate) struct Ready {
    helper: &'static Helper,
    pub program: PathBuf,
    pub data: PathBuf,
    /// For the load order, the rules and what the program writes.
    pub folder: TempDir,
    /// Files that each command gets, most of them in this folder.
    lists: Vec<(&'static str, PathBuf)>,
    pub analysis: Analysis,
    /// The names of mods, by their variant IDs. Only for the looks.
    pub mods: HashMap<String, String>,
}
impl Ready {
    /// If this file is in Data after the next deployment, which each save does by itself.
    fn has(&self, path: &str) -> Result<bool> {
        let list = fs::read_to_string(self.folder.path().join(OVER))?;
        let mut lines = list.lines().filter_map(|line| line.split_once('\t'));
        let new = lines.find(|(name, _)| name.eq_ignore_ascii_case(path));
        Ok(match new {
            Some((_, place)) => !place.is_empty(),
            None => self.data.join(path).is_file(),
        })
    }
    pub fn command(&self, what: &str) -> Command {
        let mut command = Command::new(&self.program);
        let list = self.folder.path().join("plugins.txt");
        command.arg(what).arg(&self.data).arg(list);
        for (what, name) in &self.lists {
            command.arg(what).arg(self.folder.path().join(name));
        }
        command
    }
    pub fn ask(&self, mut command: Command) -> Result<Vec<u8>> {
        self.ask_fine(&mut command, &[0])
    }
    pub fn parse<T: serde::de::DeserializeOwned>(&self, answer: &[u8]) -> Result<T> {
        self.helper.parse(answer)
    }
    /// What it says if it ends with one of these codes.
    pub fn ask_fine(&self, command: &mut Command, fine: &[i32]) -> Result<Vec<u8>> {
        self.helper.ask(command, fine, &self.data, PATIENCE)
    }

    /// Who gets what, and the files for it by their keys. None of these without rules. If nobody
    /// gets anything, only the list is there, for later.
    fn write(&self, rules: &Rules) -> Result<(Option<Plan>, Files)> {
        if rules.rules.is_empty() && rules.general.is_none() {
            return Ok(Default::default());
        }
        let [list, output] = [LIST, "output"].map(|name| self.folder.path().join(name));
        let text = serde_json::to_vec(rules).map_err(|e| PROGRAM.failed(e.to_string()))?;
        fs::write(&list, text)?;
        let mut command = self.command("write");
        command.arg(&list).arg(&output);
        let said = self.ask(command).map_err(|failure| {
            let place = format!("{}: ", list.display());
            let Some(why) = failure.message.strip_prefix(&place) else {
                return failure;
            };
            // By these words the window knows that it helps to clear the list.
            PROGRAM.failed(format!(
                "Atrium cannot read your choices. Clear the list, then choose again or take back an \
                 earlier one. The reason: {why}"
            ))
        })?;
        let plan: Plan = PROGRAM.parse(&said)?;
        let (mut files, mut made) = (Files::new(), vec![(LIST.to_owned(), list)]);
        let mut folders = Vec::from_iter((!plan.npcs.is_empty()).then(|| (String::new(), output)));
        while let Some((name, folder)) = folders.pop() {
            for file in fs::read_dir(folder)? {
                let file = file?;
                let name = format!("{name}{}", file.file_name().to_string_lossy());
                match file.file_type()?.is_dir() {
                    true => folders.push((name + "/", file.path())),
                    false => made.push((name, file.path())),
                }
            }
        }
        for (name, file) in made {
            if let Some((path, key)) = data_path(&name) {
                files.insert(key, (path, file, name, false));
            }
        }
        Ok((Some(plan), files))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        plugins::tests::{plugin, World},
        runs::Made,
        Action,
    };

    const ESP: &str = "Atrium clothing.esp";
    const INI: &str = "~Atrium clothing_DISTR.ini";

    fn stand_in() -> Option<PathBuf> {
        crate::helper::stand_in("atrium-clothing")
    }
    fn deploy(world: &mut World) {
        let target = Some(world.target());
        let plan = world.store.preview_deployment(target, |_| true).unwrap();
        assert_eq!(plan.blockers.len(), 0, "{:?}", plan.blockers);
        world.store.apply_deployment(&plan.id, |_| true).unwrap();
    }
    fn data(world: &World) -> PathBuf {
        world.dir.path().join("Skyrim Special Edition/Data")
    }
    /// Two mods with clothing, and the one that dresses people.
    fn world() -> World {
        let mut world = World::new();
        world.choose_game(&[("Data/Skyrim.esm", &plugin(1, &[]))]);
        world.store.choose_game().unwrap();
        world.add("Distributor", &[(DISTRIBUTOR, b"made up")]);
        for name in ["Silk", "Wool"] {
            let file = format!("{name}.esp");
            world.add(name, &[(&file, &plugin(0, &["Skyrim.esm"]))]);
        }
        deploy(&mut world);
        world
    }
    fn rules(groups: &[&str], clothes: Value) -> Rules {
        let rule = |group| json!({ "name": group, "who": { "groups": [group] }, "mods": ["*"], "kinds": [] });
        let rules: Vec<_> = groups.iter().map(rule).collect();
        serde_json::from_value(json!({ "rules": rules, "clothes": clothes })).unwrap()
    }
    fn ask(world: &mut World, rules: &Rules) -> Result<Value> {
        // The page can have an old revision.
        let target = Target {
            revision: 0,
            ..world.target()
        };
        Ok(json!(world.store.clothing(stand_in(), &target, rules)?))
    }
    fn keep(world: &mut World, rules: &Rules) -> Result<Kept> {
        let target = world.target();
        let store = &mut world.store;
        let kept = store.keep_clothing(stand_in(), &target, rules, &mut |_| true)?;
        if matches!(kept.made, Made::Added | Made::Updated) {
            world.rows = read_rows(&world.store.0, &target.id).unwrap();
            world.saved();
        }
        Ok(kept)
    }

    #[test]
    fn a_mod_has_the_name_that_it_has_in_atrium() {
        let mut world = world();
        let own = plugin(0, &["Skyrim.esm"]);
        world.add("Robes of the North", &[("RobesNorth.esp", &own)]);
        world.add("Wardrobe", &[("One.esp", &own), ("data/Two.esp", &own)]);
        // Only one of these two files is in the game, and that is the one of the last mod.
        world.add("Better Wool", &[("WOOL.esp", &own), ("a.txt", b"made up")]);
        deploy(&mut world);
        let is = ask(&mut world, &Rules::default()).unwrap();
        let mods = is["mods"].as_array().unwrap().iter();
        let named = mods.map(|one| (one["name"].as_str().unwrap(), one["title"].as_str()));
        let named: BTreeMap<_, _> = named.collect();
        let wool = named
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case("Wool.esp"));
        assert_eq!(wool.unwrap().1, &Some("Better Wool"));
        assert_eq!(named["Silk.esp"], Some("Silk"));
        assert_eq!(named["RobesNorth.esp"], Some("Robes of the North"));
        assert_eq!(named["One.esp"], Some("Wardrobe (One)"));
        assert_eq!(named["Two.esp"], Some("Wardrobe (Two)"));
    }

    #[test]
    fn it_finds_the_mod_whose_clothes_another_one_gives_out() {
        let mut world = world();
        world.add("Coats", &[("data/Warm Coats.esp", &plugin(0, &[]))]);
        let find = |world: &World, needs: Value| {
            let mut idle = [json!({ "name": "a_DISTR.ini", "needs": needs })];
            let profile = world.target().id;
            world.store.find_idle(&profile, &mut idle).unwrap();
            idle[0]["found"].clone()
        };
        let needs = json!(["warm coats.ESP", "Gone.esp"]);
        let coats = |on: Value| json!([{ "name": "Coats", "on": on }, null]);
        assert_eq!(find(&world, needs.clone()), coats(json!(true)));
        world.rows.last_mut().unwrap().enabled = false;
        world.save();
        assert_eq!(find(&world, needs.clone()), coats(json!(false)));
        // It stays in the library.
        world.rows.pop();
        world.save();
        assert_eq!(find(&world, needs), coats(Value::Null));
        assert_eq!(find(&world, json!([])), Value::Null);
    }

    #[test]
    fn it_says_what_the_last_game_did() {
        let world = world();
        let documents = world.dir.path().join("Documents");
        let places = Places {
            documents: Some(documents.clone()),
            ..Places::default()
        };
        let played = |program| world.store.clothing_played(program, &places);
        assert!(played(None).unwrap().is_none());
        let folder = documents.join("My Games/Skyrim Special Edition/SKSE");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join(LOG), "Anna\nBert\nCarl\n").unwrap();
        assert_eq!(played(None).unwrap_err().code, MISSING.code);
        let played = played(stand_in()).unwrap().unwrap();
        assert_eq!(played["people"], 3);
        assert!(played["at"].as_u64().unwrap() > 1_700_000_000_000);
    }

    #[test]
    fn rules_become_a_mod_that_dresses_people() {
        let mut world = world();
        let none = ask(&mut world, &Rules::default()).unwrap();
        assert_eq!(
            (&none["needed"], &none["plan"]),
            (&json!(false), &Value::Null)
        );
        assert_eq!(none["distributor"], true);
        assert_eq!(none["everyone"][1]["name"], "Farmers");
        assert_eq!(none["mods"][1]["name"], "Wool.esp");
        assert_eq!(none.get("pieces"), None);

        let guards = rules(&["Guards"], json!({}));
        let all = ask(&mut world, &guards).unwrap();
        assert_eq!(all["needed"], true);
        let first = json!({
            "id": "0xFirst~Guards.esp", "other_records": ["0xSecond~Guards.esp"],
            "name": "First of the Guards", "rule": "Guards", "what": "outfit", "woman": null, "group": "Guards",
            "gets": { "id": "0x800", "name": "Silk.esp, Wool.esp", "pieces": ["0x801~Silk.esp"] },
            "or": [{ "id": "0x802~Wool.esp", "name": "Robe" }],
            "keeps": [{ "id": "0x803~Guards.esp", "name": "Shield" }]
        });
        assert_eq!(all["plan"]["npcs"], json!([first]));
        assert_eq!(all["plan"]["not"][0]["why"], "They can follow you.");
        assert_eq!(all["plan"]["as_picked"], json!({ "Bandits": 1 }));
        // Only looking changes nothing.
        assert_eq!(read_rows(&world.store.0, "default").unwrap(), world.rows);

        let kept = keep(&mut world, &guards).unwrap();
        assert_eq!((&*kept.name, kept.made), ("Clothing Output", Made::Added));
        deploy(&mut world);
        assert!(fs::read_to_string(data(&world).join(INI))
            .unwrap()
            .contains("Silk.esp"));
        let order = world.plugins(None).unwrap();
        let own = order.last().unwrap();
        assert_eq!((&*own.name, own.enabled), (ESP, true));
        // A copy of the profile has no rules on its page yet, but the mod knows them.
        assert_eq!(
            (&none["saved"], &all["saved"]),
            (&Value::Null, &Value::Null)
        );
        let copy = ask(&mut world, &Rules::default()).unwrap();
        assert_eq!(copy["saved"], json!(guards));
        // Its own files are there now, and that is no reason to do it again.
        assert_eq!(ask(&mut world, &guards).unwrap()["needed"], false);
        assert_eq!(keep(&mut world, &guards).unwrap().made, Made::Same);

        // Other rules take the place of the last ones.
        let both = rules(&["Guards", "Farmers"], json!({ "Silk.esp": null }));
        assert_eq!(ask(&mut world, &both).unwrap()["needed"], true);
        assert_eq!(keep(&mut world, &both).unwrap().made, Made::Updated);
        assert_eq!(world.rows.len(), 4);
        deploy(&mut world);
        assert!(!fs::read_to_string(data(&world).join(INI))
            .unwrap()
            .contains("Silk.esp"));

        // What is off is not in the list, so that lists of before stay the same.
        assert_eq!(json!(both).get("covered"), None);
        let covered = Rules {
            covered: true,
            ..both.clone()
        };
        assert_eq!(keep(&mut world, &covered).unwrap().made, Made::Updated);
        let saved = &ask(&mut world, &Rules::default()).unwrap()["saved"];
        assert_eq!((saved, &saved["covered"]), (&json!(covered), &json!(true)));
        let bare = |world: &mut World, rules| ask(world, rules).unwrap()["plan"]["bare"].take();
        let gown = json!([{ "id": "0x804~Wool.esp", "name": "Gown", "men": false, "women": true }]);
        assert_eq!(bare(&mut world, &covered), gown);
        assert_eq!(bare(&mut world, &both), Value::Null);

        // Each list that was saved is still there, also if there are no rules now.
        let now = ask(&mut world, &Rules::default()).unwrap();
        let earlier = now["earlier"].as_array().unwrap();
        let lists: Vec<_> = earlier.iter().map(|one| &one["rules"]).collect();
        assert_eq!(lists, [&json!(covered), &json!(both), &json!(guards)]);
        assert!(earlier[0]["at"].as_i64().unwrap() > 1_700_000_000_000);
    }

    #[test]
    fn a_file_in_folders_goes_to_these_folders() {
        let mut world = world();
        let both = rules(&["Guards"], json!({}));
        assert_eq!(json!(both).get("sold"), None);
        let sold = Rules { sold: true, ..both };
        let all = ask(&mut world, &sold).unwrap();
        assert_eq!(
            (&all["plan"]["shops"], &all["patcher"]),
            (&json!(3), &json!(false))
        );
        assert_eq!(keep(&mut world, &sold).unwrap().made, Made::Added);
        deploy(&mut world);
        let file = "SKSE/Plugins/SkyPatcher/container/Atrium clothing.ini";
        let goods = fs::read_to_string(data(&world).join(file)).unwrap();
        assert_eq!(goods, r#"["Silk.esp", "Wool.esp"]"#);
        world.add("Patcher", &[(PATCHER, b"made up")]);
        deploy(&mut world);
        let now = ask(&mut world, &sold).unwrap();
        assert_eq!(
            (&now["needed"], &now["patcher"]),
            (&json!(false), &json!(true))
        );
        // Without the switch, the file goes.
        let bare = Rules {
            sold: false,
            ..sold
        };
        assert_eq!(keep(&mut world, &bare).unwrap().made, Made::Updated);
        deploy(&mut world);
        assert!(!data(&world).join(file).exists());
    }

    #[test]
    fn the_sliders_need_no_rules() {
        let mut world = world();
        let nothing = json!(Rules::default());
        assert_eq!(nothing.get("general"), None);
        let general = json!({ "women": { "light/elven": 20 }, "men": {}, "others": true });
        let rules = json!({ "rules": [], "general": general });
        let rules: Rules = serde_json::from_value(rules).unwrap();
        let all = ask(&mut world, &rules).unwrap();
        assert_eq!(all["types"]["mains"][0]["id"], "light");
        let (plan, looks) = (&all["plan"], &all["plan"]["looks"]);
        assert_eq!(plan["general"]["women"]["types"]["light/elven"], 1);
        assert_eq!(looks["0x800"][0]["place"], "body");
        assert_eq!(keep(&mut world, &rules).unwrap().made, Made::Added);
        deploy(&mut world);
        let now = ask(&mut world, &Rules::default()).unwrap();
        assert_eq!(now["saved"]["general"], general);
        assert_eq!(ask(&mut world, &rules).unwrap()["needed"], false);
    }

    #[test]
    fn it_sees_mods_before_they_are_deployed() {
        let mut world = world();
        let guards = rules(&["Guards"], json!({}));
        let list = |world: &mut World| {
            let (target, helper) = (world.target(), stand_in().unwrap());
            let ready = world.store.ready_for(&PROGRAM, helper, &target, false);
            let list = fs::read_to_string(ready.unwrap().folder.path().join(OVER)).unwrap();
            let mut lines: Vec<_> = list.lines().map(String::from).collect();
            lines.sort();
            lines
        };
        assert_eq!(list(&mut world), [""; 0]);
        // A file of the game that a mod replaces comes back when that mod is off.
        fs::write(data(&world).join("Game.ini"), "of the game").unwrap();
        world.add("More", &[("game.INI", b"of a mod")]);
        deploy(&mut world);
        assert_eq!(list(&mut world), [""; 0]);
        world.add("Linen", &[("Linen.esp", &plugin(0, &["Skyrim.esm"]))]);
        for at in [1, 3] {
            world.rows[at].enabled = false;
        }
        world.save();
        let lines = list(&mut world);
        let [game, linen, silk] = &*lines else {
            panic!("{lines:?}")
        };
        assert!(linen.starts_with("Linen.esp\t"), "{linen}");
        assert_eq!(silk, "Silk.esp\t");
        let (name, place) = game.split_once('\t').unwrap();
        assert!(name.eq_ignore_ascii_case("game.ini"));
        assert_eq!(fs::read_to_string(place).unwrap(), "of the game");
        let all = ask(&mut world, &guards).unwrap();
        let gets = &all["plan"]["npcs"][0]["gets"]["name"];
        assert_eq!(gets, "Wool.esp, Linen.esp");
        // Nothing in the game changes for that.
        assert!(data(&world).join("Silk.esp").exists());
        assert!(!data(&world).join("Linen.esp").exists());

        // What was made for it, and is not deployed either, is no reason to do it again.
        keep(&mut world, &guards).unwrap();
        assert_eq!(ask(&mut world, &guards).unwrap()["needed"], false);
        deploy(&mut world);
        assert_eq!(list(&mut world), [""; 0]);
        assert_eq!(ask(&mut world, &guards).unwrap()["needed"], false);
    }

    #[test]
    fn who_never_changes_belongs_to_the_profile() {
        let mut world = world();
        let guards = rules(&["Guards"], json!({}));
        let nobody = json!({ "never": [], "followers": false });
        assert_eq!(ask(&mut world, &guards).unwrap()["people"], nobody);
        keep(&mut world, &guards).unwrap();
        deploy(&mut world);
        assert_eq!(ask(&mut world, &guards).unwrap()["needed"], false);

        let first = "0xFirst~Guards.esp";
        let id = world.target().id;
        world
            .store
            .never_change(&id, vec![first.into()], true)
            .unwrap();
        world.store.followers_too(&id, true).unwrap();
        let people = json!({ "never": [first], "followers": true });
        let now = ask(&mut world, &guards).unwrap();
        assert_eq!((&now["people"], &now["needed"]), (&people, &json!(true)));
        assert_eq!(now["people_before"], nobody);
        // The other one is a follower.
        assert_eq!(
            now["plan"]["npcs"][0]["name"],
            json!("Second of the Guards")
        );
        assert_eq!(now["plan"]["not"][0]["id"], first);

        // The list has it for another PC, and the window does not get it as a rule.
        keep(&mut world, &guards).unwrap();
        deploy(&mut world);
        let now = ask(&mut world, &guards).unwrap();
        assert_eq!(now["needed"], false);
        assert_eq!(now["saved"], json!(guards));
        let list: Value =
            serde_json::from_slice(&fs::read(data(&world).join(LIST)).unwrap()).unwrap();
        assert_eq!(list["people"], people);
        assert_eq!(now["people_before"], Value::Null);
        world.store.0.execute("DELETE FROM people", []).unwrap();
        assert_eq!(ask(&mut world, &guards).unwrap()["people"], people);
    }

    #[test]
    fn what_the_user_says_about_somebody_counts_in_every_answer() {
        let mut world = world();
        let guards = rules(&["Guards"], json!({}));
        keep(&mut world, &guards).unwrap();
        deploy(&mut world);
        let id = world.target().id;
        let first = ["0xFirst~Guards.esp", "0xSecond~Guards.esp"].map(String::from);
        let tags = |world: &mut World| ask(world, &guards).unwrap()["npcs"][0]["tags"].clone();
        assert_eq!(tags(&mut world), json!(["guard", "common", "nord"]));
        let say = |world: &mut World, said: Value| {
            let said = serde_json::from_value(said).unwrap();
            world.store.tag_people(&id, &first, said).unwrap();
        };
        say(&mut world, json!({ "work": "smith" }));
        assert_eq!(tags(&mut world), json!(["smith", "common", "nord"]));
        let card = |world: &mut World| {
            let target = world.target();
            let card = world.store.person(stand_in(), None, &target, &first[0]);
            json!(card.unwrap())["clothes"]["tags"]["work"][0]["id"].clone()
        };
        assert_eq!(card(&mut world), "smith");

        // Each record of this person has it, also in the list for the game.
        assert_eq!(ask(&mut world, &guards).unwrap()["needed"], true);
        keep(&mut world, &guards).unwrap();
        deploy(&mut world);
        let list: Value =
            serde_json::from_slice(&fs::read(data(&world).join(LIST)).unwrap()).unwrap();
        let smith = json!({ "work": "smith" });
        let both = json!({ &first[0]: smith, &first[1]: smith });
        assert_eq!(list["people"]["tags"], both);
        // Without a word it is as before.
        say(&mut world, json!({}));
        assert_eq!(tags(&mut world), json!(["guard", "common", "nord"]));
        assert_eq!(card(&mut world), "guard");
    }

    #[test]
    fn clothes_have_pictures() {
        let mut world = world();
        let folder = world.store.1.join(PICTURES);
        let things = ["0x1~Silk.esp", "0x1~Silk.esp|0x2~Wool.esp", "0x3~Gone.esp"];
        let ask = |world: &mut World| {
            let (target, things) = (world.target(), things.map(String::from));
            let all = world.store.clothing_pictures(stand_in(), &target, &things);
            json!(all.unwrap())
        };
        let none = Value::Null;
        // The stand-in writes the number of the thing instead of a picture.
        let first = json!([
            { "id": things[0], "men": "data:image/png;base64,MA==", "women": none, "why": "Not for women" },
            { "id": things[1], "men": "data:image/png;base64,MQ==", "women": none, "why": "Not for women" },
            { "id": things[2], "men": none, "women": none, "why": "is not there" },
        ]);
        assert_eq!(ask(&mut world), first);
        let model = |world: &mut World, thing: &str, woman: bool| {
            let target = world.target();
            let model = world
                .store
                .clothing_model(stand_in(), &target, thing, woman, None);
            model.unwrap()
        };
        assert_eq!(
            model(&mut world, things[0], false)["shapes"][0]["triangles"],
            "AAABAAIA"
        );
        for (thing, woman) in [(things[0], true), (things[2], false)] {
            assert_eq!(
                model(&mut world, thing, woman),
                json!({ "why": "is not there" })
            );
        }
        // There is an end to how many it keeps.
        fs::write(folder.join("old"), "").unwrap();
        ask(&mut world);
        assert!(folder.join("old").exists());
        for at in 0..MOST_PICTURES {
            fs::write(folder.join(at.to_string()), "").unwrap();
        }
        assert_eq!(ask(&mut world), first);
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 2);
        // Where the program keeps the colours of clothes.
        let (target, guards) = (world.target(), rules(&["Guards"], json!({})));
        world.store.clothing(stand_in(), &target, &guards).unwrap();
        assert!(folder.join("colours.json").exists());

        for (bytes, text) in [
            (&b""[..], ""),
            (b"f", "Zg=="),
            (b"fo", "Zm8="),
            (b"foo", "Zm9v"),
            (b"foob", "Zm9vYg=="),
            (&[0xFB, 0xEF, 0xFF], "++//"),
        ] {
            assert_eq!(base64(bytes), text);
        }
    }

    #[test]
    fn it_should_run_again_if_what_it_reads_is_new() {
        let mut world = world();
        let now = |world: &World| {
            let program = Path::new("atrium-clothing.exe");
            world.store.tool_inputs(program, "default").unwrap()
        };
        let mut last = now(&world);
        assert_eq!(last.0, Some("clothing"));
        for (file, counts) in [
            ("Names.bsa", true),
            ("Strings/Silk_English.STRINGS", true),
            ("Meshes/Silk/Robe_1.nif", true),
            ("Meshes/Silk/Robe.tri", false),
            ("Textures/Silk/Robe.dds", false),
            ("Others_DISTR.ini", true),
            ("Others_KID.ini", false),
            ("SKSE/Plugins/SkyPatcher.dll", true),
            ("SKSE/Plugins/SkyPatcher/npc/Others/Guards.ini", true),
            ("SKSE/Plugins/SkyPatcher/armor/Others.ini", false),
        ] {
            world.add(&file.replace('/', " "), &[(file, b"new")]);
            let next = now(&world);
            assert_eq!(next != last, counts, "{file}");
            last = next;
        }
        // What it made itself is no reason, what the outfit builder says is one.
        keep(&mut world, &rules(&["Guards"], json!({}))).unwrap();
        let list = world.dir.path().join("list");
        fs::write(&list, "{}").unwrap();
        assert_eq!(now(&world), last);
        let files = |name: &str| {
            let (path, key) = data_path(name).unwrap();
            Files::from([(key, (path, list.clone(), name.into(), false))])
        };
        let (target, list) = (world.target(), files(outfits::LIST));
        let store = &mut world.store;
        store
            .keep_files(&target, outfits::SUBJECT, list, &mut |_| true)
            .unwrap();
        assert_ne!(now(&world), last);
    }

    #[test]
    fn a_mod_that_is_gone_or_off_needs_other_files() {
        let mut world = world();
        let guards = rules(&["Guards"], json!({}));
        keep(&mut world, &guards).unwrap();
        deploy(&mut world);
        world.rows[1].enabled = false;
        world.save();
        deploy(&mut world);
        assert_eq!(ask(&mut world, &guards).unwrap()["needed"], true);
        // What was chosen from it waits for it.
        let silk = json!({ "name": "S", "who": { "groups": ["Guards"] }, "mods": ["Silk.esp"], "kinds": [] });
        let silk = serde_json::from_value(json!({ "rules": [silk], "clothes": {} })).unwrap();
        let gone = ask(&mut world, &silk).unwrap()["plan"]["gone"].take();
        let found = json!([{ "name": "Silk", "on": false }]);
        let all = json!([{ "needs": ["Silk.esp"], "rules": ["S"], "found": found }]);
        assert_eq!(gone, all);
        assert_eq!(keep(&mut world, &guards).unwrap().made, Made::Updated);
        deploy(&mut world);
        let needs = fs::read(data(&world).join(ESP)).unwrap();
        assert!(!String::from_utf8_lossy(&needs).contains("Silk.esp"));
        // Whoever turns the mod with the clothes off can have it back.
        world.rows.last_mut().unwrap().enabled = false;
        world.save();
        deploy(&mut world);
        assert_eq!(ask(&mut world, &guards).unwrap()["needed"], true);
        assert_eq!(keep(&mut world, &guards).unwrap().made, Made::Updated);
        assert_eq!(ask(&mut world, &guards).unwrap()["needed"], false);
    }

    #[test]
    fn without_rules_it_says_which_mod_to_turn_off() {
        let mut world = world();
        let guards = rules(&["Guards"], json!({}));
        let id = keep(&mut world, &guards).unwrap().id;
        deploy(&mut world);
        assert_eq!(ask(&mut world, &Rules::default()).unwrap()["needed"], true);
        let kept = keep(&mut world, &Rules::default()).unwrap();
        assert_eq!((kept.made, &kept.id), (Made::Nothing, &id));

        // Nobody gets anything by these. They wait until the mods are back, also without the mod
        // that dresses people.
        let nobody = rules(&["Guards"], json!({ "Silk.esp": null, "Wool.esp": null }));
        world.rows[0].enabled = false;
        world.save();
        deploy(&mut world);
        assert_eq!(ask(&mut world, &nobody).unwrap()["needed"], true);
        assert_eq!(keep(&mut world, &nobody).unwrap().made, Made::Updated);
        deploy(&mut world);
        assert!(data(&world).join(LIST).is_file() && !data(&world).join(INI).exists());
        let now = ask(&mut world, &nobody).unwrap();
        assert_eq!(
            (&now["needed"], &now["saved"]),
            (&json!(false), &json!(nobody))
        );
        world.rows.last_mut().unwrap().enabled = false;
        world.save();
        let none = ask(&mut world, &Rules::default()).unwrap();
        assert_eq!(
            (&none["needed"], &none["saved"]),
            (&json!(false), &Value::Null)
        );
    }

    #[test]
    fn it_says_why_nobody_can_be_dressed() {
        let mut world = world();
        let (target, guards) = (world.target(), rules(&["Guards"], json!({})));
        let gone = world.store.clothing(None, &target, &guards).unwrap_err();
        assert_eq!(gone.code, "NO_CLOTHING_PROGRAM");
        let refuse = data(&world).join("refuse");
        fs::write(&refuse, "").unwrap();
        let refused = ask(&mut world, &guards).unwrap_err();
        let said = "There is a file refuse.";
        assert_eq!((refused.code, &*refused.message), ("CLOTHING", said));
        fs::remove_file(refuse).unwrap();
        // Only this is because of the list. Nobody has to see where it was for a moment.
        let mut never = guards.clone();
        never.rules[0]["chance"] = json!(0);
        let refused = ask(&mut world, &never).unwrap_err().message.to_string();
        assert!(refused.starts_with("Atrium cannot read your choices. "));
        assert!(refused.ends_with(" The reason: The rule \"Guards\" has no chance."));

        // What is turned on or off now counts, as the next deployment brings it.
        for (on, deployed) in [(false, false), (false, true), (true, false), (false, true)] {
            world.rows[0].enabled = on;
            world.save();
            if deployed {
                deploy(&mut world);
            }
            assert_eq!(ask(&mut world, &guards).unwrap()["distributor"], on);
        }
        assert_eq!(
            keep(&mut world, &guards).unwrap_err().code,
            "NO_DISTRIBUTOR"
        );
        // Taking the clothes away needs no such mod.
        assert_eq!(
            keep(&mut world, &Rules::default()).unwrap().made,
            Made::Nothing
        );

        let old = world.target();
        world.save();
        let store = &mut world.store;
        let stale = store.keep_clothing(stand_in(), &old, &guards, &mut |_| true);
        assert_eq!(stale.unwrap_err().code, "STALE_PROFILE");
        // The files of the open profile have to be the ones in the game.
        let copy = Action::Create {
            name: "Other".into(),
            source: Some(world.target()),
        };
        let id = world.store.execute(copy).unwrap().selected_id.unwrap();
        let other = Target { id, revision: 1 };
        let refused = world.store.clothing(stand_in(), &other, &guards);
        assert_eq!(refused.unwrap_err().code, "NOT_DEPLOYED");
    }
}
