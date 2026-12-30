//! Skyrim Special Edition on Nexus Mods: the account, the lists of Browse, and downloads.
//! The key of the person is only in memory and in the password store of the system. It goes to
//! Nexus Mods as a header, and never to the page, into a message, an address or a file.
use super::{beside, browse, imports::ARCHIVES, logs, offer, reporter, Offer};
use atrium_storage::{
    log::Source,
    needs::{self, Fits, Need},
    nexus::patient,
    Failure, Progress,
};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashMap},
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex, MutexGuard, PoisonError,
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tauri::{AppHandle, Emitter, Manager};
use ureq::{http::Response, Agent, Body};

pub mod collections;

const DOMAIN: &str = "skyrimspecialedition";
/// The number of that game, which some questions need in place of its name.
const GAME: u32 = 1704;
const PAGE: u32 = 20;
/// Nexus Mods refuses questions about the needs of more mods at a time.
pub const NEEDS_AT_ONCE: usize = 15;

const OFFLINE: Failure = Failure::new("OFFLINE", "Can’t reach Nexus Mods.");
const BAD_KEY: Failure = Failure::new(
    "NEXUS_KEY",
    "Nexus Mods does not accept this key. Copy it again from your account page.",
);
const SIGNED_OUT: Failure = Failure::new("NEXUS_FREE", "Sign in to Nexus Mods in Settings first.");
const FREE: Failure = Failure::new(
    "NEXUS_FREE",
    "Nexus Mods only lets Premium accounts download inside Atrium.",
);
const DENIED: Failure = Failure::new("NEXUS_DENIED", "Nexus Mods refused this request.");
const GONE: Failure = Failure::new("NEXUS_GONE", "Nexus Mods does not have this any more.");
const LIMIT: Failure = Failure::new(
    "NEXUS_LIMIT",
    "Nexus Mods takes no more requests from you for now. Try again later.",
);
const TROUBLE: Failure = Failure::new(
    "NEXUS",
    "Nexus Mods sent an answer that Atrium cannot use. Try again later.",
);
const STORE: Failure = Failure::new(
    "KEY_STORE",
    "Could not use the password store of this computer, so the key is not saved.",
);
const NOT_ZIP: Failure = Failure::new(
    "NOT_ZIP",
    "Atrium can only import ZIP, 7z, RAR and self-extracting EXE files.",
);
const CUT_OFF: Failure = Failure::new(
    "INCOMPLETE",
    "The download stopped before the file was complete. Try again.",
);
const CANCELLED: Failure = Failure::new("CANCELLED", "The download was cancelled.");

/// Has no `Debug`, so that it cannot end up in a message by accident.
#[derive(Clone)]
struct Key(String);
impl Key {
    fn parse(text: &str) -> Result<Self, Failure> {
        let text = text.trim();
        let fits = (1..=512).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_graphic());
        fits.then(|| Self(text.into())).ok_or(BAD_KEY)
    }
}

#[derive(Deserialize, Serialize)]
pub struct Account {
    name: String,
    #[serde(rename(deserialize = "is_premium"))]
    premium: bool,
}

/// What the page asks for. Sizes are in KB, as Nexus Mods counts them, and dates in seconds.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Query {
    text: String,
    sort: Sort,
    up: bool,
    /// Gives the pages of a random order the same order.
    seed: u32,
    offset: u32,
    since: Option<u64>,
    until: Option<u64>,
    categories: Vec<String>,
    languages: Vec<String>,
    tags: Vec<String>,
    without_tags: Vec<String>,
    description: String,
    author: String,
    uploader: String,
    adult: Option<bool>,
    size: Range,
    downloads: Range,
    endorsements: Range,
    updated: bool,
    without_mods: Vec<u32>,
}
type Range = (Option<u32>, Option<u32>);
/// The names are those of `ModsSort`.
#[derive(Clone, Copy, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "camelCase")]
enum Sort {
    CreatedAt,
    Endorsements,
    Downloads,
    UniqueDownloads,
    UpdatedAt,
    Name,
    Size,
    LastComment,
    Random,
}
#[derive(Serialize)]
#[serde(untagged)]
enum Order {
    By { direction: &'static str },
    Shuffled { seed: u32 },
}

#[derive(Serialize)]
#[serde(untagged)]
enum Value {
    Text(String),
    Number(u32),
    Flag(bool),
}
#[derive(Serialize)]
struct Clause {
    value: Value,
    op: &'static str,
}
/// A `ModsFilter`.
#[derive(Serialize)]
struct Filter {
    op: &'static str,
    #[serde(flatten)]
    fields: BTreeMap<&'static str, Vec<Clause>>,
    filter: Vec<Filter>,
}
impl Filter {
    fn new(op: &'static str) -> Self {
        Self {
            op,
            fields: BTreeMap::new(),
            filter: Vec::new(),
        }
    }
    fn text(&mut self, field: &'static str, op: &'static str, text: &str) {
        let text: String = text.trim().chars().take(200).collect();
        if !text.is_empty() {
            self.add(field, op, Value::Text(text));
        }
    }
    fn add(&mut self, field: &'static str, op: &'static str, value: Value) {
        let clauses = self.fields.entry(field).or_default();
        clauses.push(Clause { value, op });
    }
    fn range(&mut self, field: &'static str, (from, to): Range) {
        for (op, limit) in [("GTE", from), ("LTE", to)] {
            if let Some(limit) = limit {
                // Nexus Mods counts in signed numbers.
                self.add(field, op, Value::Number(limit.min(i32::MAX as u32)));
            }
        }
    }
    /// Mods with any of these values.
    fn any(&mut self, field: &'static str, values: &[String]) {
        let mut any = Self::new("OR");
        for value in values {
            any.text(field, "EQUALS", value);
        }
        if !any.fields.is_empty() {
            self.filter.push(any);
        }
    }
}
fn game() -> Filter {
    let mut all = Filter::new("AND");
    all.text("gameId", "EQUALS", &GAME.to_string());
    all
}
impl Query {
    fn filter(&self) -> Filter {
        let mut all = game();
        let mut words = Filter::new("OR");
        words.text("name", "WILDCARD", &self.text);
        words.text("nameStemmed", "MATCHES", &self.text);
        words.text("author", "WILDCARD", &self.text);
        words.text("description", "MATCHES", &self.text);
        if !words.fields.is_empty() {
            all.filter.push(words);
        }
        all.any("categoryName", &self.categories);
        all.any("languageName", &self.languages);
        for tag in &self.tags {
            all.text("tag", "EQUALS", tag);
        }
        for tag in &self.without_tags {
            all.text("tag", "NOT_EQUALS", tag);
        }
        for id in &self.without_mods {
            all.text("modId", "NOT_EQUALS", &id.to_string());
        }
        all.text("description", "MATCHES", &self.description);
        all.text("author", "WILDCARD", &self.author);
        all.text("uploader", "WILDCARD", &self.uploader);
        let date = match self.sort {
            Sort::UpdatedAt => "updatedAt",
            _ => "createdAt",
        };
        for (op, day) in [("GTE", self.since), ("LTE", self.until)] {
            if let Some(day) = day {
                all.text(date, op, &day.to_string());
            }
        }
        if let Some(adult) = self.adult {
            all.add("adultContent", "EQUALS", Value::Flag(adult));
        }
        if self.updated {
            all.add("hasUpdated", "EQUALS", Value::Flag(true));
        }
        all.range("fileSize", self.size);
        all.range("downloads", self.downloads);
        all.range("endorsements", self.endorsements);
        all
    }
    fn order(&self) -> [BTreeMap<Sort, Order>; 1] {
        let order = match self.sort {
            Sort::Random => Order::Shuffled {
                seed: self.seed.min(i32::MAX as u32),
            },
            _ => Order::By {
                direction: if self.up { "ASC" } else { "DESC" },
            },
        };
        [BTreeMap::from([(self.sort, order)])]
    }
}

/// These come from Nexus Mods and go to the page as they are. This API is not finished, so any
/// field can be missing. The page shows all of them as text.
#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct Mod {
    mod_id: u32,
    name: Option<String>,
    summary: Option<String>,
    author: Option<String>,
    version: Option<String>,
    created_at: Option<String>,
    updated_at: Option<String>,
    downloads: Option<u64>,
    endorsements: Option<u64>,
    file_size: Option<u64>,
    picture_url: Option<String>,
    thumbnail_large_url: Option<String>,
    mod_category: Option<Named>,
    tags: Option<Vec<Named>>,
    adult_content: Option<bool>,
}
#[derive(Deserialize, Serialize)]
struct Named {
    name: Option<String>,
}
const MOD: &str = "modId name summary author version createdAt updatedAt downloads endorsements \
    fileSize pictureUrl thumbnailLargeUrl modCategory{name} tags{name} \
    adultContent";

#[derive(Deserialize, Serialize)]
#[serde(rename_all(deserialize = "camelCase"))]
pub struct Mods {
    #[serde(rename(serialize = "total"))]
    total_count: u32,
    #[serde(rename(serialize = "mods"))]
    nodes: Vec<Mod>,
}
/// How many mods each category, tag and language has.
#[derive(Default, Deserialize, Serialize)]
pub struct Facets {
    #[serde(default, rename(deserialize = "categoryName"))]
    categories: HashMap<String, u32>,
    #[serde(default, rename(deserialize = "tag"))]
    tags: HashMap<String, u32>,
    #[serde(default, rename(deserialize = "languageName"))]
    languages: HashMap<String, u32>,
}
#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct ModFile {
    file_id: u32,
    /// The same for all versions of one file.
    group_id: Option<u32>,
    name: Option<String>,
    version: Option<String>,
    category: Option<String>,
    primary: Option<u32>,
    description: Option<String>,
    /// Seconds since 1970.
    date: Option<u64>,
    /// A number, but sent as text.
    size_in_bytes: Option<String>,
    /// The name of the file itself for older files, and only a place on the server for new ones.
    #[serde(skip_serializing)]
    uri: Option<String>,
    /// Without a dot. Older files do not have it, and neither do some of the first new ones.
    #[serde(skip_serializing)]
    detected_file_extension: Option<String>,
    /// What Atrium calls the file. Only the page gets this.
    #[serde(skip_deserializing)]
    filename: String,
}
const FILE: &str = "fileId groupId name version category primary description date sizeInBytes uri \
    detectedFileExtension";
impl ModFile {
    /// New files have no name of their own, so they get one like the older ones have:
    /// `SkyUI-12604-6-11-1778020881.zip`. The page reads the mod and the version from it.
    fn filename(&self, id: u32) -> String {
        let uri = self.uri.as_deref().unwrap_or_default();
        let named = uri
            .rsplit_once('.')
            .filter(|(_, end)| (1..=5).contains(&end.len()) && !end.contains('/'));
        let end = self.detected_file_extension.as_deref();
        if let Some((stem, own)) = named {
            return format!("{stem}.{}", end.unwrap_or(own));
        }
        let end = end.map(|end| format!(".{end}")).unwrap_or_default();
        let mut name = String::new();
        for c in self.name.as_deref().unwrap_or("Mod").trim().chars() {
            // A number after a dash would look like that of the mod.
            if c.is_ascii_digit() && name.ends_with('-') {
                name.pop();
                name.push('_');
            }
            name.push(if matches!(c, '/' | '\\') { '_' } else { c });
        }
        let version = self.version.as_deref().unwrap_or_default().trim();
        let version = version.trim_start_matches(['v', 'V']);
        let parts = version.split(|c: char| !c.is_ascii_alphanumeric());
        let mut version: Vec<_> = parts.filter(|part| !part.is_empty()).collect();
        if !version
            .first()
            .is_some_and(|part| part.as_bytes()[0].is_ascii_digit())
        {
            version.insert(0, "0");
        }
        let date = self.date.unwrap_or_default();
        format!("{name}-{id}-{}-{date:010}{end}", version.join("-"))
    }
}
#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct Requirement {
    mod_id: String,
    game_id: String,
    mod_name: Option<String>,
    notes: Option<String>,
    /// Where it is if not on Nexus Mods. An author wrote it, so it can be anything.
    #[serde(default)]
    url: Option<String>,
    // What the notes say about that. Nexus Mods does not send it.
    #[serde(default)]
    optional: bool,
    #[serde(default)]
    check: bool,
    #[serde(default)]
    choice: Option<u32>,
    #[serde(default)]
    fits: Option<Fits>,
}
#[derive(Serialize)]
pub struct Details {
    #[serde(rename = "mod")]
    own: Mod,
    description: String,
    needs: Vec<Requirement>,
    files: Vec<ModFile>,
}

struct Client {
    base: String,
    /// What the address of a download has to start with.
    links: &'static str,
    api: Agent,
    files: Agent,
    /// No requests until then, because Nexus Mods said so.
    pause: Mutex<Option<Instant>>,
}
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
/// Errors of the connection can hold an address, so nothing of them is passed on.
fn connection(_: ureq::Error) -> Failure {
    OFFLINE
}

impl Client {
    fn new(base: &str, links: &'static str) -> Self {
        let agent = |redirects| {
            Agent::config_builder()
                .https_only(links == "https://")
                .http_status_as_error(false)
                .user_agent(concat!("Atrium/", env!("CARGO_PKG_VERSION")))
                .max_redirects(redirects)
                .timeout_connect(Some(Duration::from_secs(15)))
                .timeout_recv_response(Some(Duration::from_secs(30)))
                .timeout_per_read(Some(Duration::from_secs(20)))
        };
        Self {
            base: base.into(),
            links,
            // A redirect could carry the key to another server.
            api: agent(0)
                .timeout_global(Some(Duration::from_secs(60)))
                .build()
                .into(),
            // Unpacking would change the size.
            files: agent(5).accept_encoding("identity").build().into(),
            pause: Mutex::default(),
        }
    }

    fn answer<T: DeserializeOwned>(
        &self,
        send: impl FnOnce() -> Result<Response<Body>, ureq::Error>,
    ) -> Result<T, Failure> {
        if lock(&self.pause).is_some_and(|until| Instant::now() < until) {
            return Err(LIMIT);
        }
        let mut response = send().map_err(connection)?;
        match response.status().as_u16() {
            200..=299 => response
                .body_mut()
                .read_json()
                .map_err(|error| match error {
                    ureq::Error::Json(error) if !error.is_io() => TROUBLE,
                    _ => OFFLINE,
                }),
            401 => Err(BAD_KEY),
            403 => Err(DENIED),
            404 => Err(GONE),
            429 => {
                let header = |name| response.headers().get(name)?.to_str().ok();
                let now = SystemTime::now().duration_since(UNIX_EPOCH);
                let now = now.map_or(0, |now| now.as_secs());
                let wait = pause(header("retry-after"), header("x-rl-hourly-reset"), now);
                *lock(&self.pause) = Some(Instant::now() + Duration::from_secs(wait));
                Err(LIMIT)
            }
            _ => Err(TROUBLE),
        }
    }
    fn rest<T: DeserializeOwned>(&self, path: &str, key: &Key) -> Result<T, Failure> {
        self.answer(|| {
            let request = self.api.get(format!("{}/v1/{path}", self.base));
            let request = request.header("Application-Name", "Atrium");
            let request = request.header("Application-Version", env!("CARGO_PKG_VERSION"));
            request.header("apikey", &key.0).call()
        })
    }
    /// Needs no key, so it does not send it either.
    fn ask<T: DeserializeOwned>(
        &self,
        query: String,
        variables: impl Serialize,
    ) -> Result<T, Failure> {
        #[derive(Serialize)]
        struct Question<V> {
            query: String,
            variables: V,
        }
        #[derive(Deserialize)]
        struct Problem {
            extensions: Option<Extensions>,
        }
        #[derive(Deserialize)]
        struct Extensions {
            code: Option<String>,
        }
        #[derive(Deserialize)]
        #[serde(bound = "T: DeserializeOwned")]
        struct Reply<T> {
            data: Option<T>,
            #[serde(default)]
            errors: Vec<Problem>,
        }
        let reply: Reply<T> = self.answer(|| {
            let request = self.api.post(format!("{}/v2/graphql", self.base));
            let request = request.header("Application-Name", "Atrium");
            let request = request.header("Application-Version", env!("CARGO_PKG_VERSION"));
            request.send_json(Question { query, variables })
        })?;
        let gone = |problem: &Problem| {
            let code = problem.extensions.as_ref().and_then(|e| e.code.as_deref());
            code == Some("NOT_FOUND")
        };
        match reply.data {
            Some(data) => Ok(data),
            None if reply.errors.iter().any(gone) => Err(GONE),
            None => Err(TROUBLE),
        }
    }

    fn account(&self, key: &Key) -> Result<Account, Failure> {
        self.rest("users/validate.json", key)
    }
    fn mods(&self, query: &Query) -> Result<Mods, Failure> {
        #[derive(Serialize)]
        struct Variables {
            filter: Filter,
            sort: [BTreeMap<Sort, Order>; 1],
            offset: u32,
            count: u32,
        }
        #[derive(Deserialize)]
        struct Data {
            mods: Mods,
        }
        let text = format!(
            "query($filter:ModsFilter,$sort:[ModsSort!],$offset:Int,$count:Int){{\
             mods(filter:$filter,sort:$sort,offset:$offset,count:$count)\
             {{totalCount nodes{{{MOD}}}}}}}"
        );
        let variables = Variables {
            filter: query.filter(),
            sort: query.order(),
            offset: query.offset,
            count: PAGE,
        };
        self.ask(text, variables).map(|data: Data| data.mods)
    }
    fn facets(&self, adult: bool) -> Result<Facets, Failure> {
        #[derive(Serialize)]
        struct Variables {
            filter: Filter,
        }
        #[derive(Deserialize)]
        struct Data {
            mods: Found,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Found {
            facets_data: Option<Facets>,
        }
        let text = "query($filter:ModsFilter){mods(filter:$filter,count:1,\
                    facets:{categoryName:[],languageName:[],tag:[]}){facetsData}}";
        let mut filter = game();
        if !adult {
            filter.add("adultContent", "EQUALS", Value::Flag(false));
        }
        let data: Data = self.ask(text.into(), Variables { filter })?;
        Ok(data.mods.facets_data.unwrap_or_default())
    }
    fn details(&self, id: u32) -> Result<Details, Failure> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Data {
            r#mod: Mod,
            more: More,
            mod_files: Vec<ModFile>,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct More {
            description: Option<String>,
            mod_requirements: Option<Requirements>,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Requirements {
            nexus_requirements: Option<Nodes>,
        }
        #[derive(Deserialize)]
        struct Nodes {
            nodes: Vec<Requirement>,
        }
        let one = format!("gameId:{GAME},modId:{id}");
        let text = format!(
            "{{mod({one}){{{MOD}}} more:mod({one}){{description modRequirements\
             {{nexusRequirements(count:100){{nodes{{modId gameId modName notes url}}}}}}}} \
             modFiles({one}){{{FILE}}}}}"
        );
        let data: Data = self.ask(text, ())?;
        let needs = data
            .more
            .mod_requirements
            .and_then(|r| r.nexus_requirements);
        let mut needs = needs.map_or(Vec::new(), |needs| needs.nodes);
        let listed: Vec<_> = needs
            .iter()
            .map(|need| {
                let page = need.mod_id.parse().ok();
                (
                    page.filter(|_| need.game_id == GAME.to_string()),
                    need.mod_name.as_deref().unwrap_or_default(),
                    need.notes.as_deref().unwrap_or_default(),
                )
            })
            .collect();
        let signs = needs::sort(&listed);
        for (need, sign) in needs.iter_mut().zip(signs) {
            (need.optional, need.check) = (sign.optional, sign.check);
            (need.choice, need.fits) = (sign.choice, sign.fits);
        }
        let mut files = data.mod_files;
        for file in &mut files {
            // As it will be called in the library.
            let name = file.filename(id);
            file.filename = safe_name(&name).unwrap_or(name);
        }
        Ok(Details {
            own: data.r#mod,
            description: data.more.description.unwrap_or_default(),
            needs,
            files,
        })
    }

    /// What the pages of up to `NEEDS_AT_ONCE` mods list as needed. Pages that are gone are left
    /// out, and so is what is not for Skyrim SE.
    fn needs(&self, ids: &[u32]) -> Result<Vec<(u32, Vec<Need>)>, Failure> {
        #[derive(Deserialize)]
        struct Data {
            mods: Nodes<Page>,
        }
        #[derive(Deserialize)]
        struct Nodes<T> {
            nodes: Vec<T>,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Page {
            mod_id: u32,
            mod_requirements: Option<Listed>,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Listed {
            nexus_requirements: Option<Nodes<Requirement>>,
        }
        #[derive(Serialize)]
        struct Variables {
            filter: Filter,
        }
        let mut filter = Filter::new("OR");
        for id in ids {
            let mut one = game();
            one.text("modId", "EQUALS", &id.to_string());
            filter.filter.push(one);
        }
        let text = format!(
            "query($filter:ModsFilter){{mods(filter:$filter,count:{NEEDS_AT_ONCE}){{nodes\
             {{modId modRequirements{{nexusRequirements(count:100)\
             {{nodes{{modId gameId modName notes}}}}}}}}}}}}"
        );
        let data: Data = self.ask(text, Variables { filter })?;
        let need = |listed: Requirement| {
            let id = listed.mod_id.parse().ok().filter(|id| *id > 0)?;
            (listed.game_id == GAME.to_string()).then(|| Need {
                mod_id: None,
                nexus_mod: Some(id),
                name: listed.mod_name.unwrap_or_else(|| format!("Mod {id}")),
                note: listed.notes.unwrap_or_default(),
                ..Need::default()
            })
        };
        let pages = data.mods.nodes.into_iter().map(|page| {
            let listed = page.mod_requirements.and_then(|r| r.nexus_requirements);
            let listed = listed.map_or(Vec::new(), |listed| listed.nodes);
            (page.mod_id, listed.into_iter().filter_map(need).collect())
        });
        Ok(pages.collect())
    }

    /// Downloads a file into `folder`, where it only gets its name once it is complete. One that
    /// is there already is not downloaded again.
    fn download(
        &self,
        key: &Key,
        folder: &Path,
        (id, file_id): (u32, u32),
        progress: impl FnMut(Progress) -> bool,
    ) -> Result<PathBuf, Failure> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Data {
            mod_files: Vec<ModFile>,
        }
        #[derive(Deserialize)]
        struct Link {
            #[serde(rename = "URI")]
            address: String,
        }
        let text = format!("{{modFiles(gameId:{GAME},modId:{id}){{{FILE}}}}}");
        let data: Data = self.ask(text, ())?;
        let mut files = data.mod_files.into_iter();
        let file = files.find(|file| file.file_id == file_id).ok_or(GONE)?;
        let name = safe_name(&file.filename(id))?;
        let size = file.size_in_bytes.and_then(|size| size.parse().ok());

        fs::create_dir_all(folder)?;
        // Atrium was closed during these.
        for entry in fs::read_dir(folder)?.flatten() {
            if entry.path().extension().is_some_and(|end| end == "part") {
                let _ = fs::remove_file(entry.path());
            }
        }
        let path = folder.join(&name);
        if size.is_some() && fs::metadata(&path).ok().map(|meta| meta.len()) == size {
            return Ok(path);
        }
        let place = format!("games/{DOMAIN}/mods/{id}/files/{file_id}/download_link.json");
        let links = self.rest::<Vec<Link>>(&place, key);
        let links = links.map_err(|failure| match failure.code {
            "NEXUS_DENIED" => FREE,
            _ => failure,
        })?;
        let link = links.iter().find(|l| l.address.starts_with(self.links));
        let address = encoded(&link.ok_or(TROUBLE)?.address);

        let part = folder.join(name + ".part");
        let saved = self.save(&address, &part, size, progress);
        let saved = saved.and_then(|()| Ok(patient(|| fs::rename(&part, &path))?));
        if saved.is_err() {
            let _ = fs::remove_file(&part);
        }
        saved.map(|()| path)
    }
    fn save(
        &self,
        address: &str,
        part: &Path,
        size: Option<u64>,
        mut progress: impl FnMut(Progress) -> bool,
    ) -> Result<(), Failure> {
        let mut report = |done, total| {
            let going = progress(Progress {
                stage: "Downloading",
                done,
                total,
                cancellable: true,
            });
            going.then_some(()).ok_or(CANCELLED)
        };
        report(0, size.unwrap_or(0))?;
        // Without the key, because this is another server.
        let mut response = self.files.get(address).call().map_err(connection)?;
        if !response.status().is_success() {
            return Err(TROUBLE);
        }
        let sent = response.body().content_length();
        if size.is_some() && sent.is_some() && size != sent {
            return Err(TROUBLE);
        }
        let expected = size.or(sent);
        let mut file = File::create(part)?;
        // Windows reserves the space at once, so a full drive shows now.
        file.set_len(expected.unwrap_or(0))?;
        let mut body = response.body_mut().as_reader();
        let mut buffer = vec![0; 128 * 1024];
        let mut done = 0;
        loop {
            let n = body.read(&mut buffer).map_err(|_| CUT_OFF)?;
            if n == 0 {
                break;
            }
            done += n as u64;
            if expected.is_some_and(|expected| done > expected) {
                return Err(TROUBLE);
            }
            file.write_all(&buffer[..n])?;
            report(done, expected.unwrap_or(0))?;
        }
        if done == 0 || expected.is_some_and(|expected| expected != done) {
            return Err(CUT_OFF);
        }
        file.sync_all()?;
        Ok(())
    }
}

/// How many seconds to wait after too many requests. `reset` is a time like
/// `2026-12-28T15:00:00+00:00`, and always in UTC and less than a day away.
fn pause(after: Option<&str>, reset: Option<&str>, now: u64) -> u64 {
    const DAY: u64 = 24 * 60 * 60;
    let clock = |text: &str| {
        let mut parts = text.get(11..19)?.split(':').map(|n| n.parse::<u64>().ok());
        let (h, m, s) = (parts.next()??, parts.next()??, parts.next()??);
        Some((h * 3600 + m * 60 + s + DAY - now % DAY) % DAY)
    };
    let after = after.and_then(|seconds| seconds.trim().parse().ok());
    let wait = after.or_else(|| reset.and_then(clock)).unwrap_or(60);
    wait.clamp(1, DAY)
}

/// A name for the file that is safe on Windows too. Refuses everything that cannot be a mod.
fn safe_name(name: &str) -> Result<String, Failure> {
    const LENGTH: usize = 150;
    let name = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let (stem, end) = name.rsplit_once('.').ok_or(NOT_ZIP)?;
    let end = end.to_ascii_lowercase();
    if !ARCHIVES.contains(&&*end) {
        return Err(NOT_ZIP);
    }
    let odd = |c: char| c.is_control() || r#"<>:"|?*"#.contains(c);
    let stem = stem.replace(odd, "_");
    // The end has the number of the mod, its version and the date.
    let skip = stem.chars().count().saturating_sub(LENGTH);
    let stem: String = stem.chars().skip(skip).collect();
    let stem = stem.trim_matches(['.', ' ']);
    let device = stem.split('.').next().unwrap_or_default().trim_end();
    let device = device.to_ascii_uppercase();
    let numbered = |name| {
        let rest = device.strip_prefix(name).map(|rest| rest.chars().count());
        rest == Some(1)
    };
    let reserved = matches!(
        &*device,
        "" | "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || numbered("COM")
        || numbered("LPT");
    Ok(format!("{}{stem}.{end}", if reserved { "_" } else { "" }))
}
/// Nexus Mods leaves spaces and the like in its addresses.
fn encoded(address: &str) -> String {
    let mut text = String::new();
    for byte in address.bytes() {
        if byte.is_ascii_graphic() && !br#""<>\^`{|}"#.contains(&byte) {
            text.push(byte.into());
        } else {
            text.push_str(&format!("%{byte:02X}"));
        }
    }
    text
}

pub struct Nexus {
    client: Client,
    /// The key once it was looked up, or nothing if there is none.
    key: Mutex<Option<Option<Key>>>,
    downloading: Mutex<()>,
    cancel: AtomicBool,
}
impl Default for Nexus {
    fn default() -> Self {
        Self {
            client: Client::new("https://api.nexusmods.com", "https://"),
            key: Mutex::default(),
            downloading: Mutex::default(),
            cancel: AtomicBool::default(),
        }
    }
}
fn entry() -> Result<keyring::Entry, Failure> {
    keyring::Entry::new("studio.apotheotic.atrium", "Nexus Mods").map_err(|_| STORE)
}
impl Nexus {
    fn key(&self) -> Result<Option<Key>, Failure> {
        let mut known = lock(&self.key);
        if let Some(key) = &*known {
            return Ok(key.clone());
        }
        let key =
            match entry()?.get_password() {
                Ok(key) => Some(Key::parse(&key)?),
                Err(keyring::Error::NoEntry) => None,
                Err(_) => return Err(Failure::new(
                    "KEY_STORE",
                    "Could not read your Nexus Mods key from the password store of this computer.",
                )),
            };
        *known = Some(key.clone());
        Ok(key)
    }
}
fn state(app: &AppHandle) -> &Nexus {
    app.state::<Nexus>().inner()
}
pub fn needs(app: &AppHandle, ids: &[u32]) -> Result<Vec<(u32, Vec<Need>)>, Failure> {
    state(app).client.needs(ids)
}
fn folder(app: &AppHandle) -> Result<PathBuf, Failure> {
    let local = app.path().app_local_data_dir();
    Ok(local
        .map_err(std::io::Error::other)?
        .join("nexus-downloads"))
}
/// The library has its own copy now, so a ZIP that Atrium downloaded can go.
// shortcut: one that is never imported stays, list them under Downloads once that exists
pub fn imported(app: &AppHandle, zip: &Path) {
    if folder(app).is_ok_and(|folder| zip.parent() == Some(&folder)) {
        let _ = fs::remove_file(zip);
    }
}

/// Who is signed in, or nothing if nobody is. Fails if somebody is but Nexus Mods cannot say who.
#[tauri::command]
pub async fn nexus_account(app: AppHandle) -> Result<Option<Account>, Failure> {
    logs::run(app, Source::Atrium, None, |app| {
        let nexus = state(app);
        let key = nexus.key()?;
        key.map(|key| nexus.client.account(&key)).transpose()
    })
    .await
}
#[tauri::command]
pub async fn nexus_sign_in(app: AppHandle, key: String) -> Result<Account, Failure> {
    logs::run(app, Source::Atrium, None, move |app| {
        let nexus = state(app);
        let key = Key::parse(&key)?;
        let account = nexus.client.account(&key)?;
        entry()?.set_password(&key.0).map_err(|_| STORE)?;
        *lock(&nexus.key) = Some(Some(key));
        super::downloads::key_changed(app);
        logs::done(app, Source::Atrium, None, "Signed in to Nexus Mods.");
        Ok(account)
    })
    .await
}
#[tauri::command]
pub async fn nexus_sign_out(app: AppHandle) -> Result<(), Failure> {
    logs::run(app, Source::Atrium, None, |app| {
        match entry()?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => {}
            Err(_) => {
                return Err(Failure::new(
                    "KEY_STORE",
                    "Could not delete the key from the password store of this computer.",
                ))
            }
        }
        *lock(&state(app).key) = Some(None);
        super::downloads::key_changed(app);
        logs::done(app, Source::Atrium, None, "Signed out of Nexus Mods.");
        Ok(())
    })
    .await
}
#[tauri::command]
pub async fn nexus_mods(app: AppHandle, query: Query) -> Result<Mods, Failure> {
    logs::run(app, Source::Library, None, move |app| {
        state(app).client.mods(&query)
    })
    .await
}
#[tauri::command]
pub async fn nexus_facets(app: AppHandle, adult: bool) -> Result<Facets, Failure> {
    logs::run(app, Source::Library, None, move |app| {
        state(app).client.facets(adult)
    })
    .await
}
#[tauri::command]
pub async fn nexus_details(app: AppHandle, id: u32) -> Result<Details, Failure> {
    logs::run(app, Source::Library, None, move |app| {
        state(app).client.details(id)
    })
    .await
}
/// Reads on these pages what the mods need. Atrium does that by itself, so unlike `LearnNeeds` it
/// neither reports progress nor keeps anything else waiting.
#[tauri::command]
pub async fn nexus_learn(app: AppHandle, pages: Vec<u32>) -> Result<(), Failure> {
    logs::run(app, Source::Atrium, None, move |app| {
        for some in pages.chunks(NEEDS_AT_ONCE) {
            let found = needs(app, some)?;
            beside(app)?.save_page_needs(&found)?;
        }
        Ok(())
    })
    .await
}
/// Opens the page of a mod or of one of its files, or the one with the key of the person.
#[tauri::command]
pub fn nexus_open(app: AppHandle, id: Option<u32>, file: Option<u32>) -> Result<(), Failure> {
    let url = match id {
        None => "https://www.nexusmods.com/users/myaccount?tab=api".into(),
        Some(id) => {
            let tab = file.map_or(String::new(), |file| format!("?tab=files&file_id={file}"));
            format!("https://www.nexusmods.com/{DOMAIN}/mods/{id}{tab}")
        }
    };
    let opened = browse(&url).map_err(|_| Failure::new("OPEN", "Could not open the browser."));
    logs::check(&app, Source::Library, None, opened)
}
/// Downloads an archive and offers it for import, as if it had been chosen in the dialog.
#[tauri::command]
pub async fn nexus_get(app: AppHandle, id: u32, file: u32) -> Result<Vec<Offer>, Failure> {
    logs::run(app, Source::Library, None, move |app| {
        let nexus = state(app);
        let Ok(_downloading) = nexus.downloading.try_lock() else {
            return Err(Failure::new("BUSY", "Atrium is still downloading a file."));
        };
        nexus.cancel.store(false, Ordering::Relaxed);
        let key = nexus.key()?.ok_or(SIGNED_OUT)?;
        let progress = reporter(&nexus.cancel, |progress| {
            let _ = app.emit("nexus-progress", progress);
        });
        let folder = folder(app)?;
        logs::done(
            app,
            Source::Library,
            None,
            "Started a download from Nexus Mods.",
        );
        let zip = nexus.client.download(&key, &folder, (id, file), progress)?;
        let offers = offer(app, &[zip])?;
        let message = format!("Downloaded {}.", offers[0].filename);
        logs::done(app, Source::Library, None, &message);
        Ok(offers)
    })
    .await
}
#[tauri::command]
pub fn nexus_cancel(app: AppHandle) {
    state(&app).cancel.store(true, Ordering::Relaxed);
}

#[cfg(test)]
mod tests;
