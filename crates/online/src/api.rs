use crate::{
    http::{self, UNEXPECTED},
    key::{self, Key},
    links::Pass,
    Failure, Result, VERSION,
};
use atrium_storage::nexus::{unix_time, GAME};
use serde::{
    de::{DeserializeOwned, IgnoredAny},
    Deserialize, Deserializer, Serialize,
};
use serde_json::json;
use std::{
    collections::BTreeMap,
    sync::{Mutex, MutexGuard, PoisonError},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use ureq::http::HeaderMap;
use url::{form_urlencoded, Url};

/// The largest pages list thousands of files, each with its description and changelog.
const MAX_ANSWER: u64 = 32 << 20;
/// Nexus Mods refuses more than 30 requests a second.
const PACE: Duration = Duration::from_millis(50);

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Account {
    pub name: String,
    pub premium: bool,
}

/// How many more requests Nexus Mods will answer. The hourly number counts once the daily one is
/// used up. Times are Unix times.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Limits {
    pub daily_remaining: u32,
    pub daily_reset: i64,
    pub hourly_remaining: u32,
    pub hourly_reset: i64,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, rename_all(serialize = "camelCase"))]
pub struct ModPage {
    pub mod_id: u32,
    #[serde(deserialize_with = "nullable")]
    pub name: String,
    #[serde(deserialize_with = "nullable")]
    pub summary: String,
    #[serde(deserialize_with = "nullable")]
    pub version: String,
    #[serde(deserialize_with = "nullable")]
    pub author: String,
    pub available: bool,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, rename_all(serialize = "camelCase"))]
pub struct ModFile {
    pub file_id: u32,
    #[serde(deserialize_with = "nullable")]
    pub name: String,
    #[serde(deserialize_with = "nullable")]
    pub version: String,
    /// 1 main, 2 update, 3 optional, 4 old, 5 miscellaneous, 6 deleted, 7 archived.
    #[serde(deserialize_with = "nullable")]
    pub category_id: u32,
    #[serde(deserialize_with = "nullable")]
    pub file_name: String,
    #[serde(deserialize_with = "nullable")]
    pub uploaded_timestamp: i64,
    pub size_in_bytes: Option<u64>,
    pub md5: Option<String>,
    pub description: Option<String>,
}
impl ModFile {
    /// Whether the author still offers this file, rather than keeping or hiding an old one.
    pub fn is_offered(&self) -> bool {
        matches!(self.category_id, 1 | 2 | 3 | 5)
    }
}

/// The author says that one file replaces another.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all(serialize = "camelCase"))]
pub struct FileUpdate {
    pub old_file_id: u32,
    pub new_file_id: u32,
    #[serde(default, deserialize_with = "nullable")]
    pub old_file_name: String,
    #[serde(default, deserialize_with = "nullable")]
    pub new_file_name: String,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, rename_all(serialize = "camelCase"))]
pub struct Files {
    pub files: Vec<ModFile>,
    pub file_updates: Vec<FileUpdate>,
}

/// One revision of a collection, which `Store::add_collection` wants to know.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct Revision {
    /// The short name of the collection in addresses.
    pub slug: String,
    pub revision: u32,
}

#[derive(Clone, Debug, Serialize)]
pub struct CollectionPage {
    #[serde(flatten)]
    pub revision: Revision,
    pub name: String,
    /// Where the API tells the addresses of the archive.
    #[serde(skip)]
    link: String,
}

#[derive(Deserialize)]
pub(crate) struct Changed {
    pub mod_id: u32,
    pub latest_file_update: i64,
}
#[derive(Deserialize)]
struct User {
    name: String,
    is_premium: bool,
}
#[derive(Deserialize)]
struct Found {
    #[serde(rename = "mod")]
    page: ModPage,
    file_details: ModFile,
}
#[derive(Deserialize)]
struct Mirror {
    #[serde(rename = "URI")]
    uri: String,
}
/// The one or the other, as Vortex expects it.
#[derive(Default, Deserialize)]
#[serde(default)]
struct Mirrors {
    download_links: Vec<Mirror>,
    download_link: Option<Mirror>,
}
/// Answers of version 2 of the API have the status of a success even if they are none.
#[derive(Deserialize)]
struct Answer {
    data: Option<Data>,
    #[serde(default, deserialize_with = "nullable")]
    errors: Vec<Refusal>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Data {
    collection_revision: Option<FoundRevision>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FoundRevision {
    revision_number: u32,
    download_link: String,
    collection: FoundCollection,
}
#[derive(Deserialize)]
struct FoundCollection {
    slug: String,
    #[serde(default, deserialize_with = "nullable")]
    name: String,
}
#[derive(Deserialize)]
struct Refusal {
    #[serde(default, deserialize_with = "nullable")]
    extensions: Extensions,
}
#[derive(Default, Deserialize)]
#[serde(default)]
struct Extensions {
    code: serde_json::Value,
}

/// Nexus Mods sends null for texts and numbers that it does not have.
fn nullable<'de, T: Default + Deserialize<'de>, D: Deserializer<'de>>(
    from: D,
) -> std::result::Result<T, D::Error> {
    Ok(Option::deserialize(from)?.unwrap_or_default())
}

pub(crate) fn now() -> i64 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    now.map_or(0, |now| now.as_secs() as i64)
}

/// The Nexus Mods API with the key of the user: version 1, and version 2 for collections.
pub struct Api {
    base: String,
    key: Mutex<Option<Key>>,
    limits: Mutex<Option<Limits>>,
    next: Mutex<Instant>,
}

impl Default for Api {
    fn default() -> Self {
        Self::at("https://api.nexusmods.com/v1/".into())
    }
}

impl Api {
    pub(crate) fn at(base: String) -> Self {
        Self {
            base,
            key: Mutex::new(key::load()),
            limits: Mutex::default(),
            next: Mutex::new(Instant::now()),
        }
    }

    fn key(&self) -> MutexGuard<'_, Option<Key>> {
        self.key.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Whose key Atrium has, once Nexus Mods said so. Never the key itself.
    pub fn account(&self) -> Option<Account> {
        let key = self.key();
        let known = key.as_ref().filter(|key| !key.name.is_empty());
        known.map(|key| Account {
            name: key.name.clone(),
            premium: key.premium,
        })
    }

    /// The limits as of the last answer.
    pub fn limits(&self) -> Option<Limits> {
        let limits = self.limits.lock();
        limits.unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// Asks Nexus Mods whose key this is, and uses it from now on if it is valid.
    pub fn set_key(&self, text: &str) -> Result<Account> {
        let text = text.trim();
        if text.is_empty() || text.len() > 1024 || !text.bytes().all(|b| b.is_ascii_graphic()) {
            return Err(Failure::new(
                "INVALID_KEY",
                "This is not a key. Copy the whole personal API key from your Nexus Mods account.",
            ));
        }
        let key = self.validate(text)?;
        *self.key() = Some(key);
        self.account().ok_or(NO_KEY)
    }

    /// Asks again whether the key still works and whether the account is Premium.
    pub fn check_key(&self) -> Result<Account> {
        let known = self.key().clone().ok_or(NO_KEY)?;
        let checked = self.validate(&known.key)?;
        let mut key = self.key();
        // The user can forget or change the key while Nexus Mods answers.
        if key.as_ref().is_some_and(|key| key.key == known.key) {
            *key = Some(checked);
        }
        drop(key);
        self.account().ok_or(NO_KEY)
    }

    /// Uses the key that the user is signed in with now, or none.
    pub fn reload_key(&self) {
        *self.key() = key::load();
    }

    fn validate(&self, key: &str) -> Result<Key> {
        let user: User = self.call(key, "users/validate.json", false, None)?;
        Ok(Key {
            key: key.to_owned(),
            name: user.name.chars().take(100).collect(),
            premium: user.is_premium,
        })
    }

    pub fn mod_page(&self, mod_id: u32) -> Result<ModPage> {
        self.game(&format!("mods/{mod_id}.json"))
    }

    /// All files of a mod, with the updates among them.
    pub fn files(&self, mod_id: u32) -> Result<Files> {
        self.game(&format!("mods/{mod_id}/files.json"))
    }

    pub fn file(&self, mod_id: u32, file_id: u32) -> Result<ModFile> {
        self.game(&format!("mods/{mod_id}/files/{file_id}.json"))
    }

    /// The pages that have a file with this MD5, which is at least one.
    pub fn find(&self, md5: &str) -> Result<Vec<(ModPage, ModFile)>> {
        const UNKNOWN: Failure = Failure::new(
            "NOT_FOUND",
            "Nexus Mods does not know this exact file, which can take a while after an upload. Enter the address of its page instead.",
        );
        if md5.len() != 32 || !md5.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(UNKNOWN);
        }
        let found: Vec<Found> = match self.game(&format!("mods/md5_search/{md5}.json")) {
            Err(failure) if failure.code == "NOT_FOUND" => return Err(UNKNOWN),
            found => found?,
        };
        let found: Vec<_> = found
            .into_iter()
            .map(|found| (found.page, found.file_details))
            .filter(|(page, file)| page.mod_id > 0 && file.file_id > 0)
            .collect();
        if found.is_empty() {
            return Err(UNKNOWN);
        }
        Ok(found)
    }

    /// Endorses a mod in the name of the user, or takes that back.
    pub fn endorse(&self, mod_id: u32, version: &str, on: bool) -> Result<()> {
        let key = self.key().clone().ok_or(NO_KEY)?.key;
        let what = if on { "endorse" } else { "abstain" };
        let body = json!({"Version": version}).to_string();
        let path = format!("games/{GAME}/mods/{mod_id}/{what}.json");
        let answer = self.call::<IgnoredAny>(&key, &path, false, Some((true, &body)));
        answer.map(drop).map_err(|failure| match failure.code {
            "NOT_FOUND" | "UNEXPECTED_ANSWER" => Failure::new(
                "ENDORSEMENT_REFUSED",
                "Nexus Mods did not take this. It wants some time to pass after you downloaded a mod, and you cannot endorse your own ones.",
            ),
            _ => failure,
        })
    }

    /// The mods that the user follows on Nexus Mods.
    pub fn tracked(&self) -> Result<Vec<u32>> {
        #[derive(Deserialize)]
        struct Tracked {
            mod_id: u32,
            domain_name: String,
        }
        let key = self.key().clone().ok_or(NO_KEY)?.key;
        let all: Vec<Tracked> = self.call(&key, "user/tracked_mods.json", false, None)?;
        let ours = all
            .into_iter()
            .filter(|tracked| tracked.domain_name == GAME);
        Ok(ours.map(|tracked| tracked.mod_id).collect())
    }
    pub fn track(&self, mod_id: u32, on: bool) -> Result<()> {
        let key = self.key().clone().ok_or(NO_KEY)?.key;
        let body = json!({"mod_id": mod_id}).to_string();
        let path = format!("user/tracked_mods.json?domain_name={GAME}");
        self.call::<IgnoredAny>(&key, &path, false, Some((on, &body)))
            .map(drop)
    }

    /// What the author wrote about each version.
    pub fn changelog(&self, mod_id: u32) -> Result<BTreeMap<String, Vec<String>>> {
        // One without any is an empty list instead of an object.
        let all: serde_json::Value = self.game(&format!("mods/{mod_id}/changelogs.json"))?;
        Ok(serde_json::from_value(all).unwrap_or_default())
    }

    /// The mods with new files of the last week or month.
    pub(crate) fn changed(&self, period: &str) -> Result<Vec<Changed>> {
        self.game(&format!("mods/updated.json?period={period}"))
    }

    /// Where to download a file, best server first. Free accounts need the pass that the website
    /// puts into its links.
    pub(crate) fn mirrors(
        &self,
        mod_id: u32,
        file_id: u32,
        pass: Option<&Pass>,
    ) -> Result<Vec<Url>> {
        let key = self.key().clone().ok_or(NO_KEY)?.key;
        let mut path = format!("games/{GAME}/mods/{mod_id}/files/{file_id}/download_link.json");
        if let Some(pass) = pass {
            let query = form_urlencoded::Serializer::new(String::new())
                .append_pair("key", &pass.key)
                .append_pair("expires", &pass.expires.to_string())
                .finish();
            path = format!("{path}?{query}");
        }
        secure(self.call(&key, &path, true, None)?)
    }

    /// What a revision of a collection is, or the newest one if there is no number.
    pub fn collection(&self, slug: &str, revision: Option<u32>) -> Result<CollectionPage> {
        let key = self.key().clone().ok_or(NO_KEY)?.key;
        let (kind, value) = match revision {
            Some(_) => (", $revision: Int!", ", revision: $revision"),
            None => ("", ""),
        };
        let query = format!(
            "query collectionRevision($slug: String!, $viewAdultContent: Boolean{kind}) {{ \
             collectionRevision(slug: $slug, viewAdultContent: $viewAdultContent{value}) {{ \
             revisionNumber downloadLink collection {{ slug name }} }} }}"
        );
        // The user asks for just this one, so what they want to see in searches does not matter.
        let mut variables = json!({"slug": slug, "viewAdultContent": true});
        if let Some(revision) = revision {
            variables["revision"] = revision.into();
        }
        let body = json!({"query": query, "variables": variables}).to_string();
        let answer: Answer = self
            .call(&key, "/v2/graphql", false, Some((true, &body)))
            .map_err(of_collection)?;
        let Some(found) = answer.data.and_then(|data| data.collection_revision) else {
            let gone = answer.errors.iter().all(|error| {
                let code = error.extensions.code.as_str().unwrap_or_default();
                code == "NOT_FOUND" || code.starts_with("COLLECTION_")
            });
            return Err(if gone { NO_COLLECTION } else { UNEXPECTED });
        };
        let slugs = (&found.collection.slug, slug);
        let same = slugs.0.eq_ignore_ascii_case(slugs.1)
            && revision.is_none_or(|wanted| wanted == found.revision_number);
        if !same || found.revision_number == 0 {
            return Err(UNEXPECTED);
        }
        Ok(CollectionPage {
            revision: Revision {
                slug: found.collection.slug,
                revision: found.revision_number,
            },
            name: found.collection.name,
            link: found.download_link,
        })
    }

    /// Where to download the archive of a collection, best server first. Vortex says that any
    /// account may do that.
    pub(crate) fn collection_mirrors(&self, of: &Revision) -> Result<Vec<Url>> {
        let page = self.collection(&of.slug, Some(of.revision))?;
        let key = self.key().clone().ok_or(NO_KEY)?.key;
        let found: Mirrors = self
            .call(&key, &page.link, false, None)
            .map_err(of_collection)?;
        let mirrors = found.download_links.into_iter().chain(found.download_link);
        secure(mirrors.collect())
    }

    fn game<T: DeserializeOwned>(&self, path: &str) -> Result<T> {
        let key = self.key().clone().ok_or(NO_KEY)?.key;
        self.call(&key, &format!("games/{GAME}/{path}"), false, None)
    }

    /// `link` tells that the request is for the download link of a file, where refusals mean
    /// something else. `sent` is what `http::send` takes.
    fn call<T: DeserializeOwned>(
        &self,
        key: &str,
        path: &str,
        link: bool,
        sent: Option<(bool, &str)>,
    ) -> Result<T> {
        let base = Url::parse(&self.base).map_err(|_| UNEXPECTED)?;
        // Some paths come from an earlier answer, and none may lead the key to another server.
        let url = base.join(path).ok();
        let url = url.filter(|url| url.origin() == base.origin());
        let url = url.ok_or(UNEXPECTED)?;
        self.wait();
        let headers = [
            ("apikey", key),
            ("application-name", "Atrium"),
            ("application-version", VERSION),
            ("accept", "application/json"),
        ];
        let until = Instant::now() + Duration::from_secs(60);
        let answer = http::send(&url, &headers, sent, Some(until))?;
        let limits = Limits::read(answer.headers());
        if limits.is_some() {
            *self.limits.lock().unwrap_or_else(PoisonError::into_inner) = limits.clone();
        }
        match answer.status().as_u16() {
            200 | 201 => {
                let bytes = http::read(answer, MAX_ANSWER)?;
                serde_json::from_slice(&bytes).map_err(|_| UNEXPECTED)
            }
            400 if link => Err(Failure::new(
                "LINK_REFUSED",
                "This link was made for another Nexus Mods account. Log in on the website with the account of your key, then click the download button there again.",
            )),
            401 => Err(Failure::new(
                "KEY_REFUSED",
                "Nexus Mods does not accept the key any more. Enter a new one.",
            )),
            403 if link => Err(Failure::new(
                "PREMIUM_NEEDED",
                "Only Premium accounts can download from within Atrium. Click “Mod manager download” on the website instead.",
            )),
            403 | 404 => Err(NOT_FOUND),
            410 if link => Err(LINK_EXPIRED),
            429 => Err(limit_reached(limits)),
            _ => Err(UNEXPECTED),
        }
    }

    /// Spreads the requests of all threads out.
    fn wait(&self) {
        let mut next = self.next.lock().unwrap_or_else(PoisonError::into_inner);
        thread::sleep(next.saturating_duration_since(Instant::now()));
        *next = Instant::now() + PACE;
    }
}

const NO_KEY: Failure = Failure::new(
    "NO_KEY",
    "Atrium needs your personal Nexus Mods key for this. Enter it first.",
);
pub(crate) const NOT_FOUND: Failure = Failure::new(
    "NOT_FOUND",
    "Nexus Mods does not have this, or its author hid it. Look at the page of the mod.",
);
const NO_COLLECTION: Failure = Failure::new(
    "NOT_FOUND",
    "Nexus Mods does not hand out this revision of the collection. Its author may have hidden or removed it. Look at the page of the collection.",
);
pub(crate) const LINK_EXPIRED: Failure = Failure::new(
    "LINK_EXPIRED",
    "This download link has expired. Click the download button on the website again, and the download goes on here.",
);

/// `call` speaks of mods.
fn of_collection(failure: Failure) -> Failure {
    if failure.code == NOT_FOUND.code {
        NO_COLLECTION
    } else {
        failure
    }
}

fn secure(mirrors: Vec<Mirror>) -> Result<Vec<Url>> {
    let mirrors: Vec<Url> = mirrors
        .iter()
        .filter_map(|mirror| Url::parse(&mirror.uri).ok())
        .filter(http::is_secure)
        .collect();
    if mirrors.is_empty() {
        return Err(UNEXPECTED);
    }
    Ok(mirrors)
}

fn limit_reached(limits: Option<Limits>) -> Failure {
    let Some(limits) = limits else {
        return Failure::new(
            "LIMIT_REACHED",
            "Nexus Mods got too many requests at once. Try again in a minute.",
        );
    };
    let reset = if limits.hourly_remaining == 0 {
        limits.hourly_reset
    } else {
        limits.daily_reset
    };
    let minutes = (reset.saturating_sub(now()) / 60 + 1).clamp(1, 24 * 60);
    Failure {
        code: "LIMIT_REACHED",
        message: format!(
            "Your account has used up its requests to Nexus Mods for now. Try again in {minutes} min."
        )
        .into(),
    }
}

impl Limits {
    fn read(headers: &HeaderMap) -> Option<Self> {
        let text = |name: &str| headers.get(name)?.to_str().ok();
        Some(Self {
            daily_remaining: text("x-rl-daily-remaining")?.parse().ok()?,
            daily_reset: unix_time(text("x-rl-daily-reset")?)?,
            hourly_remaining: text("x-rl-hourly-remaining")?.parse().ok()?,
            hourly_reset: unix_time(text("x-rl-hourly-reset")?)?,
        })
    }
}
