//! Mods that do not work together. The user says so in Mods, or a collection does.
//!
//! It is about two mods, whatever their versions, and counts in every profile. It only warns: no
//! mod goes off by itself, and nothing here stops a deployment or Skyrim.
use crate::{health::Problem, Failure, Result, Store};
use rusqlite::{params, Connection};

/// What the keys of these problems start with.
pub(crate) const CLASH: &str = "CLASH:";

pub(crate) fn add(db: &Connection, one: &str, other: &str) -> rusqlite::Result<()> {
    let sql = "INSERT OR IGNORE INTO clashes VALUES(MIN(?1,?2),MAX(?1,?2))";
    db.prepare_cached(sql)?.execute([one, other])?;
    Ok(())
}

/// Forgets what was said about mods that are gone.
pub(crate) fn tidy(db: &Connection) -> rusqlite::Result<()> {
    let sql = "DELETE FROM clashes WHERE one NOT IN (SELECT mod_id FROM variants)
        OR other NOT IN (SELECT mod_id FROM variants)";
    db.execute(sql, [])?;
    Ok(())
}

impl Store {
    /// Pairs of mods that do not work together.
    pub fn clashes(&self) -> Result<Vec<(String, String)>> {
        let mut find = self.0.prepare("SELECT one,other FROM clashes")?;
        let pairs = find.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(pairs.collect::<rusqlite::Result<_>>()?)
    }

    /// Says that two mods do not work together, or takes that back.
    pub fn set_clash(&self, one: &str, other: &str, on: bool) -> Result<()> {
        if !on {
            let sql = "DELETE FROM clashes WHERE one=MIN(?1,?2) AND other=MAX(?1,?2)";
            self.0.execute(sql, [one, other])?;
            return Ok(());
        }
        let sql = "SELECT COUNT(DISTINCT mod_id) FROM variants WHERE mod_id IN (?1,?2)";
        let known: i64 = self.0.query_row(sql, [one, other], |r| r.get(0))?;
        if known != 2 {
            return Err(Failure::new(
                "INVALID_CLASH",
                "Choose another mod from the library.",
            ));
        }
        Ok(add(&self.0, one, other)?)
    }

    /// One problem for every two of these that are both active in a profile.
    pub(crate) fn clashing(&self, profile: &str) -> Result<Vec<Problem>> {
        // The upper one of the mod order comes first.
        let mut find = self.0.prepare(
            "WITH active AS (SELECT v.id,v.mod_id,v.name,p.position FROM profile_mods p
                 JOIN variants v ON v.id=p.variant_id WHERE p.profile_id=?1 AND p.enabled)
             SELECT c.one,c.other,a.id,a.name,b.id,b.name FROM clashes c
             JOIN active a ON a.mod_id IN (c.one,c.other)
             JOIN active b ON b.mod_id IN (c.one,c.other) AND b.position>a.position
             ORDER BY a.position,b.position",
        )?;
        let all = find.query_map(params![profile], |r| {
            let [one, other, first, name, second, next]: [String; 6] = [
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
            ];
            Ok(Problem {
                key: format!("{CLASH}{one}+{other}"),
                level: "warning",
                title: format!("{name} and {next} do not work together"),
                text: "You or a collection said so, and both are active in this profile. Disable one of them.".into(),
                mods: vec![first, second],
                fix: Some("disable"),
                ..Problem::default()
            })
        })?;
        Ok(all.collect::<rusqlite::Result<_>>()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{plugins::tests::World, runs::Places, Action};

    fn family(world: &mut World, id: &str) -> String {
        let view = world.store.execute(Action::Load).unwrap();
        let found = view.variants.into_iter().find(|v| v.id == id);
        found.unwrap().mod_id
    }
    /// The title, the level and the mods of each.
    fn found(world: &mut World) -> Vec<(String, &'static str, Vec<String>)> {
        let target = world.target();
        let all = world
            .store
            .problems(&target, &Places::default(), &mut |_| true)
            .unwrap();
        let own = all.into_iter().filter(|p| p.key.starts_with(CLASH));
        own.map(|p| (p.title, p.level, p.mods)).collect()
    }

    #[test]
    fn two_active_mods_that_do_not_work_together_are_a_warning() {
        let mut world = World::new();
        world.choose_game(&[("Data/Skyrim.esm", b"made up")]);
        let ids = ["Oak", "Ash", "Elm"].map(|name| {
            let file = format!("textures/{name}.dds");
            world.add(name, &[(&file, name.as_bytes())])
        });
        let [oak, ash, elm] = ids.each_ref().map(|id| family(&mut world, id));
        // Either way round is the same.
        world.store.set_clash(&oak, &ash, true).unwrap();
        world.store.set_clash(&ash, &oak, true).unwrap();
        world.store.set_clash(&elm, &oak, true).unwrap();
        assert_eq!(world.store.clashes().unwrap().len(), 2);
        for other in [&*oak, "gone"] {
            let error = world.store.set_clash(&oak, other, true).unwrap_err();
            assert_eq!(error.code, "INVALID_CLASH");
        }

        let warning = |one: usize, other: usize| {
            let names = ["Oak", "Ash", "Elm"];
            let title = format!("{} and {} do not work together", names[one], names[other]);
            let mods = vec![ids[one].clone(), ids[other].clone()];
            (title, "warning", mods)
        };
        assert_eq!(found(&mut world), [warning(0, 1), warning(0, 2)]);
        // The names follow the mod order.
        world.rows.reverse();
        world.save();
        assert_eq!(found(&mut world), [warning(2, 0), warning(1, 0)]);
        // One of them is fine.
        world.rows[2].enabled = false;
        world.save();
        assert_eq!(found(&mut world), []);
        world.rows[2].enabled = true;
        world.save();
        world.store.set_clash(&oak, &elm, false).unwrap();
        assert_eq!(found(&mut world), [warning(1, 0)]);

        // Another profile with the same mods has the same problem.
        let create = Action::Create {
            name: "Other".into(),
            source: Some(world.target()),
        };
        let other = world.store.execute(create).unwrap().selected_id.unwrap();
        assert_ne!(other, world.target().id);
        assert_eq!(world.store.clashing(&other).unwrap().len(), 1);
    }

    #[test]
    fn it_is_about_all_versions_and_goes_with_the_last_one() {
        let mut world = World::new();
        let old = world.add("Oak", &[("a.dds", b"1")]);
        let ash = world.add("Ash", &[("b.dds", b"1")]);
        let zip = world.zip("Oak 2.zip", &[("a.dds", b"2")]);
        let new = World::details("Oak", "2.0");
        let new = world.store.import_zip(&zip, new, |_| true).unwrap();
        let [oak, other] = [&old, &ash].map(|id| family(&mut world, id));
        world.store.set_clash(&oak, &other, true).unwrap();
        let profile = world.target().id;
        assert_eq!(world.store.clashing(&profile).unwrap().len(), 1);

        // An update takes the place of the old version, which then leaves the library.
        world.rows[0].variant_id = new.variant_id.clone();
        world.save();
        world.store.remove_version(&old).unwrap();
        let problems = world.store.clashing(&profile).unwrap();
        assert_eq!(problems[0].mods, [new.variant_id.clone(), ash]);

        world.rows.remove(0);
        world.save();
        world.store.remove_version(&new.variant_id).unwrap();
        assert_eq!(world.store.clashes().unwrap(), []);
    }

    #[test]
    fn an_older_library_gets_the_table_and_keeps_its_mods() {
        let mut world = World::new();
        let ids = ["Oak", "Ash"].map(|name| world.add(name, &[("a.dds", name.as_bytes())]));
        let old = "DROP TABLE clashes; DROP TABLE replaced; PRAGMA user_version=14;";
        world.store.0.execute_batch(old).unwrap();
        world.store = Store::open(&world.store.catalogue()).unwrap();
        let [oak, ash] = ids.each_ref().map(|id| family(&mut world, id));
        world.store.set_clash(&oak, &ash, true).unwrap();
        let profile = world.target().id;
        assert_eq!(world.store.clashing(&profile).unwrap()[0].mods, ids);
    }
}
