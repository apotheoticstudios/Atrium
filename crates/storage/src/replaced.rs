//! Each run of a tool makes a new version of its mod. Those before it go, since a tool can make the
//! same again, and some of them have several GB. What the user decided cannot be made again, so it
//! stays.
use crate::{
    clothing::Files,
    logs,
    outfits::{self, Answers},
    path_key::fold,
    read_rows,
    runs::{made_from, Gathered, MADE},
    update::{Own, OWN},
    Result, Store, Target,
};
use rusqlite::{params, OptionalExtension, TransactionBehavior};
use serde_json::json;
use std::{collections::HashSet, fs};
use tempfile::TempDir;

/// How many lists of each tool stay after their versions.
const LISTS: i64 = 30;

/// The files of a mod that has nothing but the list of a tool. They are in the folder.
pub(crate) fn only_list(own: &Own, list: &[u8]) -> Result<(TempDir, Files)> {
    let folder = tempfile::tempdir()?;
    let file = folder.path().join(own.list);
    fs::write(&file, list)?;
    let name = own.list.to_owned();
    let files = [(fold(own.list), (name.clone(), file, name, false))];
    Ok((folder, files.into()))
}

impl Store {
    /// Has the version of this tool in the profile replace all others of the same mod, except those
    /// in `stay`, and removes what nothing uses. The new one is safe already, so a problem here only
    /// means that old ones take up space for longer. For callers that hold the library lock.
    pub(crate) fn replace_made(&mut self, target: &Target, subject: &str, stay: &HashSet<String>) {
        if let Err(failure) = self.note_replaced(target, subject, stay) {
            logs::error(format!("Old output of {subject}: {}", failure.message));
        }
        self.remove_replaced();
    }

    fn note_replaced(
        &mut self,
        target: &Target,
        subject: &str,
        stay: &HashSet<String>,
    ) -> Result<()> {
        let rows = read_rows(&self.0, &target.id)?;
        let Some((_, new)) = self.last_made(&rows, subject)? else {
            return Ok(());
        };
        let own = OWN.iter().find(|own| own.subject == subject);
        let list = own.map(|own| fold(own.list));
        let blobs = self.1.join("blobs");
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        {
            // A mod that somebody made of such files by hand has another name.
            let mut find = tx.prepare(
                "SELECT a.variant_id,a.added,f.digest
                 FROM archives a JOIN variants v ON v.id=a.variant_id
                 LEFT JOIN variant_files f ON f.variant_id=v.id AND f.path_key=?3
                 WHERE a.filename=?1 AND v.id LIKE ?4||'%' AND v.id<>?2
                 AND v.mod_id=(SELECT mod_id FROM variants WHERE id=?2) ORDER BY a.added,a.rowid",
            )?;
            let filename = made_from(subject);
            let mut old = find.query(params![filename, new.variant_id, list, MADE])?;
            while let Some(row) = old.next()? {
                let (id, added): (String, Option<i64>) = (row.get(0)?, row.get(1)?);
                if stay.contains(&id) {
                    tx.execute("DELETE FROM replaced WHERE variant_id=?1", [id])?;
                    continue;
                }
                let digest: Option<String> = row.get(2)?;
                let text = digest.and_then(|digest| fs::read(blobs.join(digest)).ok());
                let text = text.and_then(|text| match subject {
                    // The rest of it says what could not be built, which is long.
                    outfits::SUBJECT => Some(json!(Answers::saved(&text)).to_string()),
                    _ => String::from_utf8(text).ok(),
                });
                let sql = "INSERT OR REPLACE INTO replaced VALUES(?1,?2,?3,?4)";
                tx.execute(sql, params![id, filename, added, text])?;
            }
        }
        Ok(tx.commit()?)
    }

    /// The versions of this tool with a file that the one in the profile lacks, such as after somebody
    /// emptied the folder for its output and then made a part of it again.
    pub(crate) fn made_more(&self, target: &Target, subject: &str) -> Result<HashSet<String>> {
        let Some((_, new)) = self.last_made(&read_rows(&self.0, &target.id)?, subject)? else {
            return Ok(HashSet::new());
        };
        let sql = "SELECT DISTINCT variant_id FROM archives JOIN variant_files USING(variant_id)
             WHERE filename=?1
             AND path_key NOT IN (SELECT path_key FROM variant_files WHERE variant_id=?2)";
        let mut find = self.0.prepare(sql)?;
        let all = find.query_map([made_from(subject), new.variant_id], |r| r.get(0))?;
        Ok(all.collect::<rusqlite::Result<_>>()?)
    }

    /// Removes the replaced versions that nothing uses any more. For callers that hold the library
    /// lock.
    pub(crate) fn remove_replaced(&mut self) {
        if let Err(failure) = self.try_remove_replaced() {
            logs::error(format!("Old output of tools: {}", failure.message));
        }
    }
    fn try_remove_replaced(&mut self) -> Result<()> {
        let sql = "SELECT variant_id FROM replaced JOIN variants ON id=variant_id
             ORDER BY replaced.rowid";
        let old = {
            let mut find = self.0.prepare(sql)?;
            let old = find.query_map([], |r| r.get(0))?;
            old.collect::<rusqlite::Result<Vec<String>>>()?
        };
        for id in old {
            // The game has files of the last one until the next deployment, which would keep them in
            // `backups` for ever if the library did not have them.
            let sql = "SELECT EXISTS(SELECT 1 FROM profile_mods WHERE variant_id=?1)
                OR EXISTS(SELECT 1 FROM file_winners WHERE variant_id=?1)
                OR EXISTS(SELECT 1 FROM collection_mods WHERE ?1 IN (variant_id,changes_id))
                OR EXISTS(SELECT 1 FROM variant_files f WHERE f.variant_id=?1
                    AND f.digest IN (SELECT digest FROM managed_files)
                    AND NOT EXISTS(SELECT 1 FROM variant_files o
                        WHERE o.digest=f.digest AND o.variant_id<>?1))";
            if !self.0.query_row(sql, [&id], |r| r.get(0))? {
                // The log has what went wrong, and the others can still go.
                let _ = self.remove_now(&id);
            }
        }
        // Mods change more often than the mind of the user, so many lists are the same.
        let sql = "DELETE FROM replaced AS r
             WHERE NOT EXISTS(SELECT 1 FROM variants WHERE id=r.variant_id) AND (list IS NULL
             OR EXISTS(SELECT 1 FROM replaced n
                 WHERE n.filename=r.filename AND n.list=r.list AND n.rowid>r.rowid)
             OR (SELECT COUNT(*) FROM replaced n
                 WHERE n.filename=r.filename AND n.rowid>r.rowid)>=?1)";
        self.0.execute(sql, [LISTS])?;
        Ok(())
    }

    /// What the user had decided for a version that was replaced, when it was made, and by what, as
    /// in `archives`.
    pub(crate) fn replaced(&self, id: &str) -> Result<Option<(String, Option<i64>, String)>> {
        let sql = "SELECT list,added,filename FROM replaced
             WHERE variant_id=?1 AND list IS NOT NULL";
        let args = |r: &rusqlite::Row<'_>| Ok((r.get(0)?, r.get(1)?, r.get(2)?));
        Ok(self.0.query_row(sql, [id], args).optional()?)
    }

    /// For a version of one of our tools that is gone: another one with nothing but what the user had
    /// decided for it. The tool makes the rest again after the next deployment, since its result is
    /// out of date. None if nobody knows that, or if the user deleted the whole mod.
    pub(crate) fn again(&mut self, id: &str, family: &str) -> Result<Option<String>> {
        let Some((list, added, filename)) = self.replaced(id)? else {
            return Ok(None);
        };
        let own = OWN.iter().find(|own| made_from(own.subject) == filename);
        let sql = "SELECT name FROM variants WHERE mod_id=?1 LIMIT 1";
        let name = self.0.query_row(sql, [family], |r| r.get(0)).optional()?;
        let Some((own, name)) = own.zip(name) else {
            return Ok(None);
        };
        let (_folder, files) = only_list(own, list.as_bytes())?;
        let from = Gathered {
            name,
            filename,
            time: added.unwrap_or(crate::events::now()),
            asked: false,
            game: false,
            stays: false,
        };
        let done = self.make_version(from, files, None, &mut |_| true)?;
        Ok(Some(done.variant_id))
    }

    /// What the user decided for each version of the mod of one of our tools, also for those that
    /// are gone, and when it was made. The newest comes first.
    pub(crate) fn lists_of(&self, subject: &str, list: &str) -> Result<Vec<(i64, Vec<u8>)>> {
        let sql = "SELECT a.added,0,f.digest,a.rowid
             FROM archives a JOIN variant_files f USING(variant_id)
             WHERE a.filename=?1 AND f.path_key=?2 AND a.variant_id LIKE ?3||'%'
             AND a.added IS NOT NULL
             UNION ALL SELECT r.added,1,r.list,r.rowid FROM replaced r
             WHERE r.filename=?1 AND r.list IS NOT NULL AND r.added IS NOT NULL
             AND NOT EXISTS(SELECT 1 FROM archives a WHERE a.variant_id=r.variant_id)
             ORDER BY 1 DESC,2,4 DESC";
        let mut find = self.0.prepare(sql)?;
        let args = params![made_from(subject), fold(list), MADE];
        let all = find.query_map(args, |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        let mut lists = Vec::new();
        for one in all {
            let (added, gone, text): (i64, bool, String) = one?;
            let text = match gone {
                true => Ok(text.into_bytes()),
                false => fs::read(self.1.join("blobs").join(text)),
            };
            // Without its file, a list is lost.
            lists.extend(text.ok().map(|text| (added, text)));
        }
        Ok(lists)
    }
}
