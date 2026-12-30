use crate::{library::PROGRAM, Row};
use rusqlite::{params, Connection, Transaction};

/// Returns the profile's rows in load order. An unknown profile yields an empty list.
pub(crate) fn read_rows(db: &Connection, id: &str) -> rusqlite::Result<Vec<Row>> {
    let mut stmt = db.prepare(
        "SELECT variant_id, enabled FROM profile_mods WHERE profile_id = ?1 ORDER BY position",
    )?;
    let rows = stmt.query_map([id], |row| {
        Ok(Row {
            variant_id: row.get(0)?,
            enabled: row.get(1)?,
        })
    })?;
    rows.collect()
}

/// Replaces every row of the profile, numbering positions from zero in slice order.
/// The caller checks revision, duplicate mod families and profile existence, and must
/// roll back on error because the old rows are deleted before the new ones are inserted.
/// Leaves out programs, which must not get into Data.
pub(crate) fn replace_rows(tx: &Transaction<'_>, id: &str, rows: &[Row]) -> rusqlite::Result<()> {
    let mut delete = tx.prepare("DELETE FROM profile_mods WHERE profile_id = ?1")?;
    delete.execute([id])?;

    let mut insert = tx.prepare(
        "INSERT INTO profile_mods (profile_id, position, variant_id, enabled)
         VALUES (?1, ?2, ?3, ?4)",
    )?;
    let mods = rows
        .iter()
        .filter(|row| !row.variant_id.starts_with(PROGRAM));
    for (position, row) in (0_i64..).zip(mods) {
        insert.execute(params![id, position, row.variant_id, row.enabled])?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open_db() -> Connection {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        let tx = db.transaction().unwrap();
        tx.execute_batch(include_str!("schema.sql")).unwrap();
        tx.execute_batch(
            "INSERT INTO variants (id, mod_id, name, version, category, author) VALUES
                 ('a', 'mod-a', 'Mod A', '1.0', 'test', 'tester'),
                 ('b', 'mod-b', 'Mod B', '1.0', 'test', 'tester'),
                 ('c', 'mod-c', 'Mod C', '1.0', 'test', 'tester');
             INSERT INTO profiles (id, name) VALUES ('p1', 'First'), ('p2', 'Second');",
        )
        .unwrap();
        tx.commit().unwrap();
        db
    }

    fn row(variant_id: &str, enabled: bool) -> Row {
        Row {
            variant_id: variant_id.to_string(),
            enabled,
        }
    }

    fn save(db: &mut Connection, id: &str, rows: &[Row]) {
        let tx = db.transaction().unwrap();
        replace_rows(&tx, id, rows).unwrap();
        tx.commit().unwrap();
    }

    #[test]
    fn keeps_order_and_flags() {
        let mut db = open_db();
        let rows = vec![row("c", true), row("a", false), row("b", true)];
        save(&mut db, "p1", &rows);
        assert_eq!(read_rows(&db, "p1").unwrap(), rows);

        let first: i64 = db
            .query_row(
                "SELECT position FROM profile_mods WHERE profile_id = 'p1' AND variant_id = 'c'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(first, 0);
    }

    #[test]
    fn replaces_only_the_given_profile() {
        let mut db = open_db();
        let other = vec![row("a", true), row("b", false)];
        save(&mut db, "p2", &other);
        save(
            &mut db,
            "p1",
            &[row("a", true), row("b", true), row("c", true)],
        );

        let reordered = vec![row("b", false), row("a", true)];
        save(&mut db, "p1", &reordered);
        assert_eq!(read_rows(&db, "p1").unwrap(), reordered);

        save(&mut db, "p1", &[]);
        assert!(read_rows(&db, "p1").unwrap().is_empty());
        assert_eq!(read_rows(&db, "p2").unwrap(), other);
    }

    #[test]
    fn rollback_restores_previous_rows() {
        let mut db = open_db();
        let original = vec![row("a", true), row("b", false)];
        save(&mut db, "p1", &original);

        let tx = db.transaction().unwrap();
        let result = replace_rows(&tx, "p1", &[row("c", true), row("missing", true)]);
        assert!(result.is_err());
        assert_ne!(read_rows(&tx, "p1").unwrap(), original);
        tx.rollback().unwrap();

        assert_eq!(read_rows(&db, "p1").unwrap(), original);
    }
}
