//! Collections on Nexus Mods: the list of Browse and what is in one. Neither needs a key.
use super::*;

/// What the page asks for.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Search {
    text: String,
    sort: By,
    up: bool,
    offset: u32,
    categories: Vec<String>,
    /// A version of Skyrim, as `sets_facets` names it.
    version: String,
    adult: Option<bool>,
}
/// The names are those of `CollectionsSearchSort`.
#[derive(Clone, Copy, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "camelCase")]
enum By {
    Endorsements,
    Downloads,
    Rating,
    UpdatedAt,
    CreatedAt,
}
impl Search {
    fn filter(&self) -> Filter {
        let mut all = game();
        // This one looks into the summary as well.
        all.text("generalSearch", "WILDCARD", &self.text);
        all.any("categoryName", &self.categories);
        all.text("gameVersion", "EQUALS", &self.version);
        if let Some(adult) = self.adult {
            all.add("adultContent", "EQUALS", Value::Flag(adult));
        }
        all
    }
    fn order(&self) -> [BTreeMap<By, Order>; 1] {
        let direction = if self.up { "ASC" } else { "DESC" };
        [BTreeMap::from([(self.sort, Order::By { direction })])]
    }
}

/// One collection for the list, or for the page in all detail.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Set {
    slug: String,
    name: String,
    summary: String,
    author: String,
    category: Option<String>,
    downloads: u64,
    endorsements: u64,
    /// How many percent of the ratings are good, if there are any.
    rating: Option<u32>,
    ratings: u32,
    updated_at: Option<String>,
    created_at: Option<String>,
    thumbnail: Option<String>,
    picture: Option<String>,
    adult: bool,
    /// The newest one. Without it, there is nothing to install.
    revision: Option<u32>,
    mods: u32,
    bytes: u64,
    /// The versions of Skyrim that it is made for.
    versions: Vec<String>,
}
#[derive(Serialize)]
pub struct Sets {
    total: u32,
    sets: Vec<Set>,
}
/// How many collections each category and each version of Skyrim has.
#[derive(Default, Deserialize, Serialize)]
pub struct SetFacets {
    #[serde(default, rename(deserialize = "categoryName"))]
    categories: HashMap<String, u32>,
    #[serde(default, rename(deserialize = "gameVersion"))]
    versions: HashMap<String, u32>,
}
/// A revision with all that is in it.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SetDetails {
    set: Set,
    /// This is Markdown, unlike the description of a mod.
    description: String,
    instructions: String,
    mods: Vec<SetMod>,
}
#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct SetMod {
    name: String,
    version: String,
    optional: bool,
    /// Its page and file on Nexus Mods. A mod from another site has neither.
    mod_id: Option<u32>,
    file_id: Option<u32>,
}

// The answers of Nexus Mods. This API is not finished, so any field can be missing.
#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Listed {
    slug: Option<String>,
    name: Option<String>,
    summary: Option<String>,
    description: Option<String>,
    endorsements: Option<u64>,
    total_downloads: Option<u64>,
    /// A number, but sent as text.
    overall_rating: Option<String>,
    overall_rating_count: Option<u32>,
    updated_at: Option<String>,
    created_at: Option<String>,
    adult_content: Option<bool>,
    category: Option<Named>,
    user: Option<Named>,
    tile_image: Option<Picture>,
    latest_published_revision: Option<Box<Revision>>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Picture {
    thumbnail_url: Option<String>,
    url: Option<String>,
}
#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Revision {
    revision_number: Option<u32>,
    mod_count: Option<u32>,
    /// A number, but sent as text.
    total_size: Option<String>,
    adult_content: Option<bool>,
    game_versions: Option<Vec<GameVersion>>,
    installation_info: Option<String>,
    mod_files: Option<Vec<File>>,
    external_resources: Option<Vec<Resource>>,
    collection: Option<Listed>,
}
#[derive(Deserialize)]
struct GameVersion {
    reference: Option<String>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct File {
    file_id: Option<u32>,
    optional: Option<bool>,
    version: Option<String>,
    file: Option<OnPage>,
}
#[derive(Deserialize)]
struct OnPage {
    name: Option<String>,
    r#mod: Option<Owner>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Owner {
    mod_id: Option<u32>,
    name: Option<String>,
}
#[derive(Deserialize)]
struct Resource {
    name: Option<String>,
    optional: Option<bool>,
    version: Option<String>,
}
const REVISION: &str = "revisionNumber modCount totalSize adultContent gameVersions{reference}";
const SET: &str = "slug name summary endorsements totalDownloads overallRating overallRatingCount \
    updatedAt createdAt adultContent category{name} user{name} \
    tileImage{thumbnailUrl(size:med) url}";

impl Listed {
    /// None if nobody could ask for it.
    fn set(self, revision: Option<Revision>) -> Option<Set> {
        let picture = self.tile_image;
        let (thumbnail, picture) = picture.map_or((None, None), |p| (p.thumbnail_url, p.url));
        let revision = revision.unwrap_or_default();
        let ratings = self.overall_rating_count.unwrap_or_default();
        let rating = self
            .overall_rating
            .and_then(|text| text.parse::<f64>().ok());
        let versions = revision.game_versions.unwrap_or_default().into_iter();
        Some(Set {
            slug: self.slug.filter(|slug| is_slug(slug))?,
            name: self.name.unwrap_or_else(|| "Unnamed collection".into()),
            summary: self.summary.unwrap_or_default(),
            author: self.user.and_then(|user| user.name).unwrap_or_default(),
            category: self.category.and_then(|category| category.name),
            downloads: self.total_downloads.unwrap_or_default(),
            endorsements: self.endorsements.unwrap_or_default(),
            rating: rating
                .filter(|_| ratings > 0)
                .map(|part| part.round() as u32),
            ratings,
            updated_at: self.updated_at,
            created_at: self.created_at,
            thumbnail: thumbnail.or_else(|| picture.clone()),
            picture,
            adult: self.adult_content == Some(true) || revision.adult_content == Some(true),
            revision: revision.revision_number,
            mods: revision.mod_count.unwrap_or_default(),
            bytes: revision
                .total_size
                .and_then(|text| text.parse().ok())
                .unwrap_or_default(),
            versions: versions.filter_map(|version| version.reference).collect(),
        })
    }
}
/// It ends up in links and addresses.
fn is_slug(slug: &str) -> bool {
    (1..=40).contains(&slug.len()) && slug.bytes().all(|b| b.is_ascii_alphanumeric())
}

impl Client {
    fn sets(&self, search: &Search) -> Result<Sets, Failure> {
        #[derive(Serialize)]
        struct Variables {
            filter: Filter,
            sort: [BTreeMap<By, Order>; 1],
            offset: u32,
            count: u32,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Data {
            collections_v2: Found,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Found {
            total_count: u32,
            nodes: Vec<Listed>,
        }
        let text = format!(
            "query($filter:CollectionsSearchFilter,$sort:[CollectionsSearchSort!],$offset:Int,\
             $count:Int){{collectionsV2(filter:$filter,sort:$sort,offset:$offset,count:$count)\
             {{totalCount nodes{{{SET} latestPublishedRevision{{{REVISION}}}}}}}}}"
        );
        let variables = Variables {
            filter: search.filter(),
            sort: search.order(),
            offset: search.offset,
            count: PAGE,
        };
        let found = self.ask::<Data>(text, variables)?.collections_v2;
        let sets = found.nodes.into_iter().filter_map(|mut listed| {
            let newest = listed.latest_published_revision.take();
            listed.set(newest.map(|own| *own))
        });
        Ok(Sets {
            total: found.total_count,
            sets: sets.collect(),
        })
    }

    fn set_facets(&self, adult: bool) -> Result<SetFacets, Failure> {
        #[derive(Serialize)]
        struct Variables {
            filter: Filter,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Data {
            collections_v2: Found,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Found {
            facets_data: Option<SetFacets>,
        }
        let text = "query($filter:CollectionsSearchFilter){collectionsV2(filter:$filter,count:1,\
                    facets:{categoryName:[],gameVersion:[]}){facetsData}}";
        let mut filter = game();
        if !adult {
            filter.add("adultContent", "EQUALS", Value::Flag(false));
        }
        let data: Data = self.ask(text.into(), Variables { filter })?;
        Ok(data.collections_v2.facets_data.unwrap_or_default())
    }

    /// Without a number, this is about the newest revision.
    fn set_details(&self, slug: &str, revision: Option<u32>) -> Result<SetDetails, Failure> {
        #[derive(Serialize)]
        struct Variables<'a> {
            slug: &'a str,
            revision: Option<u32>,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Data {
            collection_revision: Option<Revision>,
        }
        let text = format!(
            "query($slug:String!,$revision:Int){{collectionRevision(slug:$slug,\
             revision:$revision,domainName:\"{DOMAIN}\",viewAdultContent:true){{{REVISION} \
             installationInfo collection{{{SET} description}} \
             modFiles{{fileId optional version file{{name mod{{modId name}}}}}} \
             externalResources{{name optional version}}}}}}"
        );
        if !is_slug(slug) {
            return Err(GONE);
        }
        let data: Data = self.ask(text, Variables { slug, revision })?;
        let mut found = data.collection_revision.ok_or(GONE)?;
        let mut listed = found.collection.take().ok_or(GONE)?;
        let description = listed.description.take().unwrap_or_default();
        let instructions = found.installation_info.take().unwrap_or_default();
        let files = found.mod_files.take().unwrap_or_default().into_iter();
        let mut mods: Vec<_> = files.map(File::listed).collect();
        let others = found.external_resources.take().unwrap_or_default();
        mods.extend(others.into_iter().map(|other| SetMod {
            name: other.name.unwrap_or_else(|| "Mod".into()),
            version: other.version.unwrap_or_default(),
            optional: other.optional == Some(true),
            mod_id: None,
            file_id: None,
        }));
        Ok(SetDetails {
            set: listed.set(Some(found)).ok_or(GONE)?,
            description,
            instructions,
            mods,
        })
    }
}
impl File {
    fn listed(self) -> SetMod {
        let (name, owner) = self
            .file
            .map_or((None, None), |file| (file.name, file.r#mod));
        let (mod_id, page) = owner.map_or((None, None), |owner| (owner.mod_id, owner.name));
        SetMod {
            // Many files are only called something like “Main file”.
            name: page.or(name).unwrap_or_else(|| "Mod".into()),
            version: self.version.unwrap_or_default(),
            optional: self.optional == Some(true),
            mod_id,
            file_id: self.file_id,
        }
    }
}

#[tauri::command]
pub async fn nexus_sets(app: AppHandle, search: Search) -> Result<Sets, Failure> {
    logs::run(app, Source::Library, None, move |app| {
        state(app).client.sets(&search)
    })
    .await
}
#[tauri::command]
pub async fn nexus_set_facets(app: AppHandle, adult: bool) -> Result<SetFacets, Failure> {
    logs::run(app, Source::Library, None, move |app| {
        state(app).client.set_facets(adult)
    })
    .await
}
#[tauri::command]
pub async fn nexus_set(
    app: AppHandle,
    slug: String,
    revision: Option<u32>,
) -> Result<SetDetails, Failure> {
    logs::run(app, Source::Library, None, move |app| {
        state(app).client.set_details(&slug, revision)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::{super::tests::*, *};

    /// What it was asked, without any spaces.
    fn asked(server: &Server) -> Vec<String> {
        let seen = server.seen.lock().unwrap();
        let bare = |text: &String| text.split_whitespace().collect();
        seen.iter().map(bare).collect()
    }
    fn search() -> Search {
        Search {
            text: String::new(),
            sort: By::Endorsements,
            up: false,
            offset: 0,
            categories: Vec::new(),
            version: String::new(),
            adult: None,
        }
    }

    #[test]
    fn a_search_names_only_what_was_chosen() {
        let server = serve(|_, _| ok(r#"{"data":{"collectionsV2":{"totalCount":0,"nodes":[]}}}"#));
        let found = server.client.sets(&search()).unwrap();
        assert_eq!((found.total, found.sets.len()), (0, 0));
        let all = Search {
            text: " pine trees ".into(),
            sort: By::UpdatedAt,
            up: true,
            offset: 40,
            categories: vec!["Themed".into(), "Essentials".into()],
            version: "1.6.1170.0".into(),
            adult: Some(false),
        };
        server.client.sets(&all).unwrap();
        let seen = asked(&server);
        assert!(!seen[0].contains("apikey") && !seen[0].contains("generalSearch"));
        assert!(!seen[0].contains("adultContent\":["));
        for part in [
            r#""generalSearch":[{"value":"pinetrees","op":"WILDCARD"}]"#,
            r#""categoryName":[{"value":"Themed","op":"EQUALS"},{"value":"Essentials","op":"EQUALS"}]"#,
            r#""gameVersion":[{"value":"1.6.1170.0","op":"EQUALS"}]"#,
            r#""adultContent":[{"value":false,"op":"EQUALS"}]"#,
            r#""sort":[{"updatedAt":{"direction":"ASC"}}]"#,
            r#""offset":40"#,
        ] {
            assert!(seen[1].contains(part), "{part} in {}", seen[1]);
        }
    }

    #[test]
    fn a_list_works_with_whatever_nexus_mods_leaves_out() {
        let server = serve(|_, _| {
            ok(r#"{"data":{"collectionsV2":{"totalCount":7,"nodes":[
                {"slug":"ab12","name":"Pines","endorsements":3,"totalDownloads":40,
                 "overallRating":"74.6","overallRatingCount":9,"adultContent":false,
                 "category":{"name":"Themed"},"user":{"name":"Ash"},
                 "tileImage":{"thumbnailUrl":null,"url":"https://x/a.webp"},
                 "latestPublishedRevision":{"revisionNumber":4,"modCount":12,"totalSize":"5000000000",
                  "adultContent":true,"gameVersions":[{"reference":"1.6.1170.0"},{"reference":null}]}},
                {"slug":"cd","overallRating":"0","overallRatingCount":0,"latestPublishedRevision":null},
                {"slug":"../evil","name":"No name for an address"},
                {"name":"Nameless"}]}}}"#)
        });
        let found = server.client.sets(&search()).unwrap();
        assert_eq!(found.total, 7);
        let [pines, bare] = &found.sets[..] else {
            panic!("only two can be opened")
        };
        assert_eq!(
            (pines.rating, pines.ratings, pines.adult),
            (Some(75), 9, true)
        );
        assert_eq!(
            (pines.revision, pines.mods, pines.bytes),
            (Some(4), 12, 5_000_000_000)
        );
        assert_eq!(pines.versions, ["1.6.1170.0"]);
        assert_eq!(pines.thumbnail.as_deref(), Some("https://x/a.webp"));
        assert_eq!((bare.rating, bare.revision), (None, None));
        assert_eq!(bare.name, "Unnamed collection");
    }

    #[test]
    fn a_revision_says_what_is_in_it() {
        let server = serve(|_, _| {
            ok(
                r#"{"data":{"collectionRevision":{"revisionNumber":2,"modCount":3,"totalSize":null,
                "gameVersions":null,"installationInfo":"Read me",
                "collection":{"slug":"ab12","name":"Pines","description":"**All**"},
                "modFiles":[
                 {"fileId":70,"optional":false,"version":"1.2","file":{"name":"Main","mod":{"modId":7,"name":"Oak"}}},
                 {"fileId":80,"optional":true,"version":null,"file":{"name":"Ash","mod":null}},
                 {"fileId":90,"optional":null,"version":null,"file":null}],
                "externalResources":[{"name":"ENB","optional":true,"version":"0.5"}]}}}"#,
            )
        });
        let details = server.client.set_details("ab12", Some(2)).unwrap();
        assert_eq!(details.set.revision, Some(2));
        assert_eq!(
            (&*details.description, &*details.instructions),
            ("**All**", "Read me")
        );
        let one = |name: &str, version: &str, optional, mod_id, file_id| SetMod {
            name: name.into(),
            version: version.into(),
            optional,
            mod_id,
            file_id,
        };
        let expected = [
            one("Oak", "1.2", false, Some(7), Some(70)),
            one("Ash", "", true, None, Some(80)),
            one("Mod", "", false, None, Some(90)),
            one("ENB", "0.5", true, None, None),
        ];
        assert_eq!(details.mods, expected);
        let refused = server.client.set_details("a/b", None);
        assert_eq!(refused.err().unwrap().code, "NEXUS_GONE");
        assert_eq!(server.seen.lock().unwrap().len(), 1);

        let gone = serve(|_, _| ok(r#"{"data":{"collectionRevision":null}}"#));
        let gone = gone.client.set_details("ab12", None);
        assert_eq!(gone.err().unwrap().code, "NEXUS_GONE");
    }

    #[test]
    fn the_filters_come_with_their_numbers() {
        let server = serve(|_, _| {
            ok(
                r#"{"data":{"collectionsV2":{"facetsData":{"categoryName":{"Themed":5},"gameVersion":{"1.5.97.0":2}}}}}"#,
            )
        });
        let facets = server.client.set_facets(false).unwrap();
        assert_eq!(facets.categories["Themed"], 5);
        assert_eq!(facets.versions["1.5.97.0"], 2);
        assert!(asked(&server)[0].contains(r#""adultContent":[{"value":false"#));
    }
}
