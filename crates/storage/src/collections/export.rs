//! Writes the mods of a profile as a collection, which Vortex can read as well.
use super::{
    manifest::{
        describe, tidy, Choices, Details, Entry, Hashed, Info, Manifest, ModRule, PluginState,
        Source, FILE,
    },
    pack, Note, PluginRules, BUNDLE, MADE,
};
use crate::{
    check,
    installer::saved_choices,
    library,
    nexus::GAME,
    preview::{data_path, own_key, Analysis, ROOT},
    runs,
    unpack::{self, hex},
    Failure, LibraryFile, Progress, Result, Store, Target,
};
use rusqlite::{params, OptionalExtension};
use serde::Deserialize;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeSet, HashMap},
    io::{ErrorKind, Write},
    path::Path,
};
use zip::{write::SimpleFileOptions, CompressionMethod, ZipWriter};

/// Vortex refuses other lengths for the name of a collection.
const NAME: std::ops::RangeInclusive<usize> = 3..=36;
/// Mods with one file in common, up to which each gets a rule for each other one.
const MANY: usize = 16;

/// What the user says about their own collection.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Export {
    pub name: String,
    pub author: String,
    pub description: String,
    pub install_instructions: String,
    /// The versions whose files the collection has. It only says where to get the others.
    pub bundled: Vec<String>,
}

/// How a version got into the library.
struct Known {
    name: String,
    version: String,
    category: String,
    author: String,
    family: String,
    digest: String,
    filename: String,
    bytes: u64,
    choices: Option<String>,
    page: Option<u32>,
    file: Option<u32>,
}

/// The path of a file for Vortex. A mod with files beside the game program has all of them there.
fn outside(path: &str, beside: bool) -> String {
    match data_path(path) {
        Some((path, key)) if key.starts_with(ROOT) => path[ROOT.len()..].to_owned(),
        Some((path, _)) if beside => format!("Data/{path}"),
        _ => path.to_owned(),
    }
}

impl Store {
    /// Writes the mods of a profile that are on as a collection to `dest`, where no file can be
    /// yet. `analysis` is the result of a check of that profile, and `plugin_rules` are its rules
    /// for LOOT. The notes name the mods that need attention before others get the collection.
    pub fn export_collection(
        &self,
        target: &Target,
        analysis: &Analysis,
        about: Export,
        plugin_rules: PluginRules,
        dest: &Path,
        mut progress: impl FnMut(Progress) -> bool,
    ) -> Result<Vec<Note>> {
        let progress: &mut unpack::Report<'_> = &mut progress;
        let name = tidy(&about.name, 100, "");
        if !NAME.contains(&name.chars().count()) {
            return Err(Failure::new(
                "INVALID_NAME",
                "Use a name with 3 to 36 characters for the collection.",
            ));
        }
        let _guard = library::lock(&self.1)?;
        check(&self.0, target)?;

        let mut manifest = Manifest {
            info: Info {
                name,
                author: tidy(&about.author, 80, "Unknown"),
                description: about.description,
                install_instructions: about.install_instructions,
                domain_name: GAME.into(),
                game_versions: self
                    .selected_game()?
                    .and_then(|game| game.runtime)
                    .into_iter()
                    .collect(),
            },
            plugin_rules,
            collection_config: json!({"recommendNewProfile": true, "excludePluginRules": false}),
            ..Manifest::default()
        };
        let mut files = Vec::new();
        let [mut unknown, mut made, mut brought] = [const { Vec::new() }; 3];
        let mut families = HashMap::new();
        let mut places = HashMap::new();
        for (at, id) in analysis.order.iter().enumerate() {
            unpack::report(
                progress,
                "Reading mods",
                at as u64,
                analysis.order.len() as u64,
            )?;
            let known = self.known(id)?;
            let mut entry = self.entry(target, id, &known, progress)?;
            // Nobody can get what Atrium made itself, such as files that a collection changed.
            if known.filename.starts_with(MADE) || about.bundled.contains(id) {
                let folder = format!("Bundled {} - {}", at + 1, known.name);
                let folder = folder.replace(['<', '>', ':', '"', '/', '\\', '|', '?', '*'], "_");
                let folder = folder.trim_end_matches(['.', ' ']);
                let list = self.list_files(id)?;
                let digests: Vec<_> = list.iter().map(|file| file.digest.clone()).collect();
                self.heal(&digests, progress)?;
                for file in list {
                    let blob = library::object(&self.1, &file.digest, false)?;
                    let path = outside(&file.path, entry.beside_game());
                    files.push((format!("bundled/{folder}/{path}"), blob));
                }
                entry.source = Source {
                    kind: BUNDLE.into(),
                    file_expression: Some(folder.to_owned()),
                    tag: entry.source.tag,
                    ..Source::default()
                };
                (entry.choices, entry.hashes) = (None, Vec::new());
                brought.push(known.name.clone());
            } else if id.starts_with(runs::MADE) {
                let what = "Make these files on your own";
                entry.source.instructions = format!("{what}: {}", known.filename);
                made.push(known.name.clone());
            } else if entry.source.kind != "nexus" {
                unknown.push(known.name.clone());
            }
            families.insert(known.family, at);
            places.insert(id.as_str(), at);
            manifest.mods.push(entry);
        }

        if files.len() >= unpack::MAX_ENTRIES {
            return Err(Failure::new(
                "COLLECTION_LIMIT",
                "These mods have too many files for a collection. Leave some out, and say where to get those mods instead.",
            ));
        }

        // Vortex wants a rule for every two mods with a file in common.
        let mut pairs = BTreeSet::new();
        for file in &analysis.files {
            let providers = file.providers.iter();
            let all = providers.filter_map(|p| places.get(p.variant_id.as_str()).copied());
            let all: Vec<_> = all.collect();
            for (i, later) in all.iter().enumerate() {
                // shortcut: only neighbours if many mods have a file, such as a readme. Write all
                // pairs if Vortex users have to sort such mods by hand.
                let first = if all.len() > MANY {
                    i.saturating_sub(1)
                } else {
                    0
                };
                pairs.extend(all[first..i].iter().map(|earlier| (*earlier, *later)));
            }
            if file.reason == "override" && places.contains_key(file.winner_id.as_str()) {
                let providers = file.providers.iter();
                let above = providers.skip_while(|p| p.variant_id != file.winner_id);
                for provider in above.skip(1) {
                    let Some(&at) = places.get(provider.variant_id.as_str()) else {
                        continue;
                    };
                    let entry = &mut manifest.mods[at];
                    let own = match own_key(&self.0, &provider.variant_id, &file.key)? {
                        Some(_) => file.path.rsplit('/').next().unwrap_or_default(),
                        None => &file.path,
                    };
                    let path = outside(own, entry.beside_game());
                    entry.file_overrides.push(path.replace('/', "\\"));
                }
            }
        }
        let rules = crate::priority::read(&self.0, &target.id)?.rules;
        pairs.extend(
            rules.iter().filter_map(|rule| {
                Some((*families.get(&rule.before)?, *families.get(&rule.after)?))
            }),
        );
        manifest.mod_rules = pairs
            .into_iter()
            .map(|(earlier, later)| ModRule {
                kind: "after".into(),
                source: manifest.mods[later].reference(),
                reference: manifest.mods[earlier].reference(),
            })
            .collect();
        let plugins = self.load_order(&target.id, analysis)?.into_iter();
        let plugins = plugins.filter(|plugin| !plugin.fixed && plugin.variant_id.is_some());
        manifest.plugins = plugins
            .map(|plugin| PluginState {
                name: plugin.name,
                enabled: Some(plugin.enabled),
            })
            .collect();

        let folder = dest
            .parent()
            .filter(|folder| !folder.as_os_str().is_empty());
        let part = tempfile::Builder::new()
            .prefix(".atrium-export-")
            .tempfile_in(folder.unwrap_or(Path::new(".")))?;
        let mut zip = ZipWriter::new(part);
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        zip.start_file(FILE, options)
            .map_err(std::io::Error::from)?;
        zip.write_all(&manifest.write().map_err(std::io::Error::from)?)?;
        pack(&mut zip, CompressionMethod::Deflated, files, progress)?;
        let part = zip.finish().map_err(std::io::Error::from)?;
        part.as_file().sync_all()?;
        part.persist_noclobber(dest)
            .map_err(|error| match error.error.kind() {
                ErrorKind::AlreadyExists => Failure::new(
                    "NAME_TAKEN",
                    "There already is a file with this name. Choose another name.",
                ),
                _ => error.error.into(),
            })?;

        let mut notes = Vec::new();
        Note::add(&mut notes, "Atrium does not know which file on Nexus Mods these mods come from, so others have to find them on their own. Set the page of each mod, or say in the instructions where to get it.", unknown);
        Note::add(&mut notes, "These mods were made on this computer, so nobody else has them. Include their files if you may share them, or say in the instructions how to make them.", made);
        Note::add(
            &mut notes,
            "The collection has the files of these mods. Only share it if you may share them.",
            brought,
        );
        Ok(notes)
    }

    fn known(&self, id: &str) -> Result<Known> {
        let known = self.0.query_row(
            "SELECT v.name,v.version,v.category,v.author,v.mod_id,a.digest,a.filename,a.bytes,
                    a.choices,n.mod_id,n.file_id
             FROM variants v JOIN archives a ON a.variant_id=v.id
             LEFT JOIN nexus_files n ON n.variant_id=v.id WHERE v.id=?1",
            params![id],
            |r| {
                Ok(Known {
                    name: r.get(0)?,
                    version: r.get(1)?,
                    category: r.get(2)?,
                    author: r.get(3)?,
                    family: r.get(4)?,
                    digest: r.get(5)?,
                    filename: r.get(6)?,
                    bytes: r.get(7)?,
                    choices: r.get(8)?,
                    page: r.get(9)?,
                    file: r.get(10)?,
                })
            },
        );
        known.optional()?.ok_or(Failure::new(
            "MISSING_VERSION",
            "The library has no files for one of the mods. Remove it from the profile first.",
        ))
    }

    fn entry(
        &self,
        target: &Target,
        id: &str,
        known: &Known,
        progress: &mut unpack::Report<'_>,
    ) -> Result<Entry> {
        let mut hash = Sha256::new();
        hash.update(id);
        let stem = Path::new(&known.filename).file_stem();
        let mut source = Source {
            mod_id: known.page,
            file_id: known.file,
            md5: self.archive_md5(&known.digest, progress)?,
            file_size: Some(known.bytes),
            file_expression: stem.map(|stem| stem.to_string_lossy().into_owned()),
            tag: Some(hex(hash)[..16].to_owned()),
            update_policy: Some("exact".into()),
            ..Source::default()
        };
        // Vortex cannot handle a mod on Nexus Mods without the number of its file.
        let (kind, find) = match (known.page, known.file) {
            (Some(_), Some(_)) => ("nexus", None),
            (Some(page), None) => {
                source.url = Some(format!(
                    "https://www.nexusmods.com/{GAME}/mods/{page}?tab=files"
                ));
                (
                    "browse",
                    Some("Download this file from the page of the mod"),
                )
            }
            _ => ("manual", Some("Find this file on your own")),
        };
        source.kind = kind.into();
        if let Some(find) = find {
            source.instructions = format!("{find}: {}", known.filename);
        }
        let mut entry = Entry {
            name: known.name.clone(),
            version: known.version.clone(),
            author: known.author.clone(),
            domain_name: GAME.into(),
            details: Details {
                category: known.category.clone(),
                ..Details::default()
            },
            source,
            ..Entry::default()
        };
        let files = self.data_files(id)?;
        if files.keys().any(|key| key.starts_with(ROOT)) {
            entry.details.kind = "dinput".into();
            return self.exactly(entry, files, progress);
        }
        let Some(choices) = saved_choices(known.choices.clone()) else {
            return Ok(entry);
        };
        // The installer of an archive can only repeat what it can do on its own.
        let package = match self.stored_package(id, &mut *progress) {
            Err(failure) if failure.code != "MISSING_ARCHIVE" => return Err(failure),
            package => package.ok().filter(|package| package.kind == "fomod"),
        };
        if let Some(package) = package {
            let plan = self.plan(&package, Some(&target.id), &choices)?;
            let same = plan.files.len() == files.len()
                && plan.files.iter().all(|(key, (_, at))| {
                    let file = files.get(key);
                    file.is_some_and(|(_, file)| file.bytes == package.files.list[*at].bytes)
                });
            if same {
                entry.choices = Some(Choices {
                    kind: "fomod".into(),
                    options: describe(&plan.steps, &plan.choices),
                });
                return Ok(entry);
            }
        }
        self.exactly(entry, files, progress)
    }

    /// Names every file.
    fn exactly(
        &self,
        mut entry: Entry,
        files: HashMap<String, (String, LibraryFile)>,
        progress: &mut unpack::Report<'_>,
    ) -> Result<Entry> {
        let digests: Vec<_> = files.values().map(|(_, f)| f.digest.clone()).collect();
        self.heal(&digests, progress)?;
        for (path, file) in files.into_values() {
            let blob = library::object(&self.1, &file.digest, false)?;
            entry.hashes.push(Hashed {
                path: outside(&path, entry.beside_game()).replace('/', "\\"),
                md5: unpack::md5(&blob, progress)?,
            });
        }
        entry.hashes.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(entry)
    }
}
