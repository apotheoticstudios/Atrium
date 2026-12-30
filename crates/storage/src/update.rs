//! Outfits, clothes and looks are made by programs beside Atrium, each into a mod of its own. What
//! the user decided is a list in that mod, so a profile has everything that such a tool needs.
use crate::{
    clothing, looks, outfits, path_key::fold, preview::Winners, priority, read_rows, Result, Store,
};
use rusqlite::{params, OptionalExtension};
use std::fs;

pub(crate) struct Own {
    pub kind: &'static str,
    /// Its mod has files that this wrote.
    pub subject: &'static str,
    /// The file with what the user decided, at the top of its mod.
    pub list: &'static str,
}
/// In the order in which they run, because each one looks at what those before it made.
pub(crate) const OWN: [Own; 3] = [
    Own {
        kind: "outfits",
        subject: outfits::SUBJECT,
        list: outfits::LIST,
    },
    Own {
        kind: "clothing",
        subject: clothing::SUBJECT,
        list: clothing::LIST,
    },
    Own {
        kind: "looks",
        subject: looks::SUBJECT,
        list: looks::LIST,
    },
];

/// What the user decided for one of these tools.
pub(crate) struct List {
    pub text: Vec<u8>,
    /// The version of its own mod that this is from. None if another mod brought it.
    pub made: Option<String>,
}

impl Store {
    /// The list of one of these tools, if a profile uses it at all. The one in its own mod counts,
    /// if that is on. Else it is the one that wins in `Atrium lists`, where a mod of settings has it.
    pub(crate) fn list_of(&self, profile: &str, own: &Own) -> Result<Option<List>> {
        let rows = read_rows(&self.0, profile)?;
        let read = |digest: String| fs::read(self.1.join("blobs").join(digest));
        let made = self.last_made(&rows, own.subject)?;
        if let Some((_, row)) = made.filter(|(_, row)| row.enabled) {
            let sql = "SELECT digest FROM variant_files WHERE variant_id=?1 AND path_key=?2";
            let args = params![row.variant_id, fold(own.list)];
            let list = self.0.query_row(sql, args, |r| r.get(0)).optional()?;
            if let Some(digest) = list {
                let (text, made) = (read(digest)?, Some(row.variant_id));
                return Ok(Some(List { text, made }));
            }
        }
        // Most profiles have none, and to work out what wins takes a moment.
        let key = format!("atrium lists/{}.json", own.kind);
        let sql = "SELECT 1 FROM profile_mods p JOIN variant_files f USING(variant_id)
             WHERE p.profile_id=?1 AND p.enabled AND f.path_key=?2";
        if !self.0.prepare(sql)?.exists([profile, &key])? {
            return Ok(None);
        }
        let policy = priority::read(&self.0, profile)?;
        let order = priority::resolve(&self.0, &rows, &policy.rules)?;
        let winners = Winners::read(&self.0, &self.1, &order.order, &policy)?;
        let list = winners.files().find(|(path, _)| *path == key);
        let list = list
            .map(|(_, file)| read(file.digest.clone()))
            .transpose()?;
        Ok(list.map(|text| List { text, made: None }))
    }
}
