//! What is in the BSA archives of a profile. The game uses it like loose files, so mods can hide
//! each other's files there as well.
use crate::{
    check, library,
    path_key::{check_path, fold},
    plugins::decode,
    preview::{Analysis, Blocker, PreviewFile, Provider},
    Result, Store, Target,
};
use std::{
    fs::File,
    io::{BufReader, Read},
};

/// What a plugin loads beside itself, by what follows its name.
const ENDINGS: [&str; 2] = [".bsa", " - textures.bsa"];

impl Store {
    /// Like the check of a profile that `analysis` comes from, but for the files in its archives.
    /// It lists the ones that several mods have, with the file that the game uses last. The path
    /// of a provider is the name of its archive, and its digest the one of that archive.
    pub fn archive_files(&self, target: &Target, analysis: &Analysis) -> Result<Analysis> {
        let _guard = library::lock(&self.1)?;
        check(&self.0, target)?;
        let loose = |key: &str| {
            let at = analysis.files.binary_search_by(|f| f.key.as_str().cmp(key));
            let file = &analysis.files[at.ok()?];
            let mut providers = file.providers.iter();
            providers.find(|p| p.variant_id == file.winner_id).cloned()
        };
        let (mut packed, mut blockers) = (Vec::new(), Vec::new());
        // An archive that loads later wins, in the order of the plugins.
        for plugin in self.load_order(&target.id, analysis)? {
            let name = fold(&plugin.name);
            let Some((name, _)) = name.rsplit_once('.').filter(|_| plugin.enabled) else {
                continue;
            };
            for archive in ENDINGS
                .iter()
                .filter_map(|end| loose(&format!("{name}{end}")))
            {
                let blob = library::object(&self.1, &archive.digest, false)?;
                let names = File::open(blob).ok();
                let names = names.and_then(|file| list(BufReader::new(file), archive.bytes));
                match names {
                    Some(names) => packed.extend(names.into_iter().map(|((path, key), bytes)| {
                        let provider = Provider {
                            bytes,
                            ..archive.clone()
                        };
                        (key, path, provider)
                    })),
                    None => blockers.push(Blocker {
                        code: "DAMAGED_ARCHIVE".into(),
                        message: "Atrium cannot read this archive, and neither may the game. Import the mod again.".into(),
                        path: archive.path,
                    }),
                }
            }
        }
        // Equal keys stay in the order of the plugins, because this sort is stable.
        packed.sort_by(|a, b| a.0.cmp(&b.0));
        let same = |a: &(String, _, _), b: &(String, _, _)| a.0 == b.0;
        let files = packed.chunk_by(same).filter_map(|same| {
            let (key, path, _) = &same[0];
            let mut providers: Vec<Provider> = Vec::new();
            // The game prefers every loose file to every archive.
            for next in same.iter().map(|(.., p)| p.clone()).chain(loose(key)) {
                providers.retain(|known| known.variant_id != next.variant_id);
                providers.push(next);
            }
            let winner = providers.last().filter(|_| providers.len() > 1)?;
            Some(PreviewFile {
                key: key.clone(),
                path: path.clone(),
                winner_id: winner.variant_id.clone(),
                reason: "priority".into(),
                operation: None,
                before_digest: None,
                also: None,
                providers,
            })
        });
        Ok(Analysis {
            files: files.collect(),
            blockers,
            labels: analysis.labels.clone(),
            order: analysis.order.clone(),
        })
    }
}

/// The path, comparison key and packed size of each file in a BSA of Skyrim. None if it is
/// damaged or something else. `size` is the size of the archive.
pub(crate) fn list(mut archive: impl Read, size: u64) -> Option<Vec<((String, String), u64)>> {
    const NAMES: u32 = 0b11;
    const BIG_ENDIAN: u32 = 0x40;
    let mut start = [0; 36];
    archive.read_exact(&mut start).ok()?;
    let number = |bytes: &[u8], at: usize| {
        let bytes = bytes.get(at..at + 4)?;
        Some(u32::from_le_bytes(bytes.try_into().ok()?))
    };
    // The tables follow each other without gaps, so nothing needs the offsets in them.
    let folder_size = match (number(&start, 4)?, number(&start, 8)?) {
        (0x68, 36) => 16,
        (0x69, 36) => 24,
        _ => return None,
    };
    let flags = number(&start, 12)?;
    if &start[..4] != b"BSA\0" || flags & NAMES != NAMES || flags & BIG_ENDIAN != 0 {
        return None;
    }
    let count = |at| number(&start, at).map(u64::from);
    let (folders, files, folder_names, file_names) =
        (count(16)?, count(20)?, count(24)?, count(28)?);
    let length = folders * (folder_size + 1) + folder_names + files * 16 + file_names;
    if length > size {
        return None;
    }
    let mut tables = Vec::new();
    archive.take(length).read_to_end(&mut tables).ok()?;
    let (counts, rest) = tables.split_at_checked((folders * folder_size) as usize)?;
    let names_at = rest.len().checked_sub(file_names as usize)?;
    let (mut records, names) = rest.split_at(names_at);
    let mut names = names.split(|byte| *byte == 0);

    let mut found = Vec::new();
    for folder in counts.chunks_exact(folder_size as usize) {
        let (&length, rest) = records.split_first()?;
        let (name, mut rest) = rest.split_at_checked(length.into())?;
        let name = decode(name.strip_suffix(b"\0").unwrap_or(name));
        for _ in 0..number(folder, 8)? {
            let file = decode(names.next()?);
            let path = format!("{name}\\{file}").replace('\\', "/");
            // Two bits of the size say how the file is packed.
            let size = number(rest, 8)? & 0x3FFF_FFFF;
            // Nothing else can take the place of a file whose name Windows does not allow.
            found.extend(check_path(&path, false).map(|path| (path, size.into())));
            rest = rest.get(16..)?;
        }
        records = rest;
    }
    Some(found)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{Action, Inspect, Metadata, Row};
    use std::io::Write;
    use tempfile::tempdir;
    use zip::{write::SimpleFileOptions, ZipWriter};

    /// An archive without content.
    pub fn bsa(version: u32, folders: &[(&str, &[&str])]) -> Vec<u8> {
        let [mut counts, mut records, mut names] = [const { Vec::new() }; 3];
        let (mut files, mut folder_names) = (0, 0);
        for (folder, inside) in folders {
            counts.extend([7; 8]);
            counts.extend((inside.len() as u32).to_le_bytes());
            counts.resize(counts.len() + if version == 0x69 { 12 } else { 4 }, 0);
            records.push(folder.len() as u8 + 1);
            records.extend(folder.as_bytes());
            records.push(0);
            folder_names += folder.len() as u32 + 1;
            for file in *inside {
                records.extend([7; 8]);
                records.extend((1 << 30 | 5_u32).to_le_bytes());
                records.extend([0; 4]);
                names.extend(file.as_bytes());
                names.push(0);
                files += 1;
            }
        }
        let mut all = b"BSA\0".to_vec();
        let count = folders.len() as u32;
        for number in [
            version,
            36,
            3,
            count,
            files,
            folder_names,
            names.len() as u32,
            0,
        ] {
            all.extend(number.to_le_bytes());
        }
        [all, counts, records, names].concat()
    }

    fn paths(bytes: &[u8]) -> Option<Vec<String>> {
        let found = list(bytes, bytes.len() as u64)?;
        assert!(found.iter().all(|(_, size)| *size == 5));
        Some(found.into_iter().map(|((path, _), _)| path).collect())
    }

    #[test]
    fn reads_the_names_and_refuses_everything_that_is_damaged() {
        let folders: [(&str, &[&str]); 3] = [
            ("textures\\Snow", &["a.dds", "b.dds"]),
            ("meshes", &[]),
            ("sound", &["c.wav"]),
        ];
        for version in [0x68, 0x69] {
            let whole = bsa(version, &folders);
            let expected = ["textures/Snow/a.dds", "textures/Snow/b.dds", "sound/c.wav"];
            assert_eq!(paths(&whole).unwrap(), expected);
            for length in 0..whole.len() {
                assert_eq!(paths(&whole[..length]), None, "{length}");
            }
            for at in 0..whole.len() {
                for value in [0, 1, 0xFF] {
                    let mut damaged = whole.clone();
                    damaged[at] = value;
                    // This only must not panic, or ask for more memory than the file has bytes.
                    list(&damaged[..], damaged.len() as u64);
                }
            }
        }
        assert_eq!(paths(&bsa(0x67, &folders)), None, "Oblivion");
        assert_eq!(paths(&bsa(0x69, &[])).unwrap(), [""; 0]);
        let odd = bsa(
            0x69,
            &[("..\\..", &["x.dll"]), ("a", &["con.dds", "ok.dds"])],
        );
        assert_eq!(paths(&odd).unwrap(), ["a/ok.dds"]);
    }

    #[test]
    fn later_archives_win_and_loose_files_beat_them_all() {
        let tmp = tempdir().unwrap();
        let mut store = Store::open(&tmp.path().join("local.db")).unwrap();
        let one = |name: &'static str| bsa(0x69, &[("textures", &["Same.dds", name])]);
        let twice = bsa(0x69, &[("textures", &["same.dds", "own.dds"])]);
        // A plugin that Atrium cannot read stays in the list, which is all this needs.
        let mods: [&[(&str, &[u8])]; 5] = [
            &[("A.esp", b"a"), ("A.bsa", &one("a.dds"))],
            &[("B.esp", b"b"), ("b - Textures.bsa", &one("b.dds"))],
            &[
                ("C.esp", b"c"),
                ("C.bsa", &twice),
                ("textures/own.dds", b"x"),
            ],
            &[("textures/A.DDS", b"loose"), ("Unused.bsa", &one("b.dds"))],
            &[("Bad.esp", b"d"), ("Bad.bsa", b"BSA")],
        ];
        let mut rows = Vec::new();
        for (files, number) in mods.iter().zip(1..) {
            let path = tmp.path().join("mod.zip");
            let mut zip = ZipWriter::new(File::create(&path).unwrap());
            for (name, content) in *files {
                zip.start_file(*name, SimpleFileOptions::default()).unwrap();
                zip.write_all(content).unwrap();
            }
            zip.finish().unwrap();
            let details = Metadata {
                name: format!("Mod {number}"),
                version: "1".into(),
                category: String::new(),
                author: String::new(),
            };
            let variant_id = store
                .import_zip(&path, details, |_| true)
                .unwrap()
                .variant_id;
            let enabled = true;
            rows.push(Row {
                variant_id,
                enabled,
            });
        }
        let ids: Vec<_> = rows.iter().map(|row| row.variant_id.clone()).collect();
        let mut target = Target {
            id: "default".into(),
            revision: 1,
        };
        let save = Action::Save {
            target: target.clone(),
            rows,
            policy: None,
        };
        store.execute(save).unwrap();
        target.revision = 2;
        let request = Inspect {
            target: target.clone(),
            draft: None,
        };
        let analysis = store.inspect(request, None).unwrap().analysis.unwrap();

        let shown = |store: &Store| {
            let found = store.archive_files(&target, &analysis).unwrap();
            assert_eq!(found.blockers.len(), 1);
            assert_eq!(found.blockers[0].path, "Bad.bsa");
            let file = |file: &PreviewFile| {
                let who = |id| ids.iter().position(|known| known == id).unwrap() + 1;
                let who = file
                    .providers
                    .iter()
                    .map(|p| (who(&p.variant_id), p.path.clone()));
                (file.path.clone(), who.collect::<Vec<_>>())
            };
            found.files.iter().map(file).collect::<Vec<_>>()
        };
        let who = |list: &[(usize, &str)]| -> Vec<(usize, String)> {
            list.iter()
                .map(|(id, path)| (*id, path.to_string()))
                .collect()
        };
        let a = (
            "textures/a.dds".into(),
            who(&[(1, "A.bsa"), (4, "textures/A.DDS")]),
        );
        let all = who(&[(1, "A.bsa"), (2, "b - Textures.bsa"), (3, "C.bsa")]);
        assert_eq!(
            shown(&store),
            [a.clone(), ("textures/Same.dds".into(), all)]
        );

        // The order of the plugins decides, and a plugin that is off loads nothing.
        let mut lines: Vec<_> = store.plugins(&target, &analysis, None).unwrap();
        lines.sort_by_key(|plugin| std::cmp::Reverse(plugin.name.clone()));
        let mut lines: Vec<crate::plugins::Line> = lines.iter().map(Into::into).collect();
        lines
            .iter_mut()
            .find(|line| line.name == "B.esp")
            .unwrap()
            .enabled = false;
        store.plugins(&target, &analysis, Some(lines)).unwrap();
        let rest = who(&[(3, "C.bsa"), (1, "A.bsa")]);
        assert_eq!(shown(&store), [a, ("textures/same.dds".into(), rest)]);

        let summary = store.archive_files(&target, &analysis).unwrap().summary(1);
        assert_eq!(
            (summary.counts[&ids[0]].wins, summary.counts[&ids[0]].losses),
            (1, 1)
        );
    }
}
