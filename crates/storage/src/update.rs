//! Outfits, clothes and looks are made by programs beside Atrium, each into a mod of its own. What
//! the user decided is a list in that mod, so a profile has everything that such a tool needs.
use crate::{
    clothing,
    health::{Basis, Problem},
    helper::Helper,
    library, looks,
    outfits::{self, Answers, Kept},
    path_key::fold,
    preview::Winners,
    priority, read_rows,
    replaced::only_list,
    runs::Made,
    select,
    unpack::{self, hex},
    Action, Failure, Inspect, Result, Store, Target,
};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    borrow::Cow,
    fs,
    path::{Path, PathBuf},
};

pub(crate) struct Own {
    pub kind: &'static str,
    pub program: Helper,
    /// Its mod has files that this wrote.
    pub subject: &'static str,
    /// The file with what the user decided, at the top of its mod.
    pub list: &'static str,
    /// What it makes, in a sentence.
    makes: &'static str,
}
/// In the order in which they run, because each one looks at what those before it made.
pub(crate) const OWN: [Own; 3] = [
    Own {
        kind: "outfits",
        program: outfits::PROGRAM,
        subject: outfits::SUBJECT,
        list: outfits::LIST,
        makes: "outfits",
    },
    Own {
        kind: "clothing",
        program: clothing::PROGRAM,
        subject: clothing::SUBJECT,
        list: clothing::LIST,
        makes: "clothes",
    },
    Own {
        kind: "looks",
        program: looks::PROGRAM,
        subject: looks::SUBJECT,
        list: looks::LIST,
        makes: "looks",
    },
];
/// Whether a tool finds its list there: in its own mod or in one with settings.
pub(crate) fn is_list(key: &str) -> bool {
    key.starts_with("atrium lists/") || OWN.iter().any(|own| fold(own.list) == key)
}
/// Where the program of each one is, if it is there.
pub(crate) type Programs = [Option<PathBuf>; OWN.len()];
pub(crate) fn programs() -> Programs {
    OWN.map(|own| own.program.find())
}

/// Which outfits to build.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum Build {
    /// All. If only BodySlide can build some of them, nothing is kept yet.
    Yes,
    /// Also these, with the BodySlide that the user confirmed.
    BodySlide,
    /// All but these, which asks nothing.
    Without,
}

/// What one step of an update did.
#[derive(Debug, Default, Serialize)]
pub struct Updated {
    /// What was made again, as in `Own::makes`. The profile has it now, so another step can follow.
    made: Option<&'static str>,
    /// How many outfits only BodySlide can build. If all were wanted, nothing is kept yet.
    left: u64,
    /// The mods whose clothes people wear for the first time.
    news: Option<clothing::News>,
    /// How many outfits could not be built.
    lost: usize,
    /// What did not work. The tools after it wait.
    failed: Option<Broken>,
}
#[derive(Debug, Serialize)]
pub struct Broken {
    makes: &'static str,
    message: Cow<'static, str>,
    /// Skyrim would not start with the last result, so that is off now.
    off: bool,
}

/// One of these tools that has not seen all of a profile yet.
struct Due {
    list: List,
    reads: String,
}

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

    /// The version with the plugin for clothes, if an update repairs or removes it before Skyrim
    /// starts. It can need mods that are gone.
    pub(crate) fn repairs(&self, profile: &str) -> Result<Option<String>> {
        if programs()[1].is_none() || self.is_trial(profile)? {
            return Ok(None);
        }
        Ok(self.list_of(profile, &OWN[1])?.and_then(|list| list.made))
    }

    /// Whether a tool is in use in a profile and has not seen all of it. `basis` is only worked out
    /// if that matters.
    fn due(&self, profile: &str, own: &Own, basis: &mut Option<Basis>) -> Result<Option<Due>> {
        let Some(list) = self.list_of(profile, own)? else {
            return Ok(None);
        };
        let Some(reads) = self.reads_of(profile, own, basis)? else {
            return Ok(None);
        };
        let sql = "SELECT reads,variant_id FROM seen WHERE profile_id=?1 AND kind=?2";
        let mut find = self.0.prepare_cached(sql)?;
        let seen: Option<(String, Option<String>)> = find
            .query_row([profile, own.kind], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?;
        let same = seen.is_some_and(|(then, made)| then == reads && made == list.made);
        // Outfits always make a mod, so one that is not there yet got lost on its way.
        let due = !same || (own.kind == "outfits" && list.made.is_none());
        Ok(due.then_some(Due { list, reads }))
    }
    fn reads_of(
        &self,
        profile: &str,
        own: &Own,
        basis: &mut Option<Basis>,
    ) -> Result<Option<String>> {
        let basis = match basis {
            Some(basis) => basis,
            none => none.insert(self.basis(profile)?),
        };
        let reads = self.reads(basis, own.kind, profile)?;
        if own.kind == "outfits" {
            return Ok(reads);
        }
        // These leave out whom the user names.
        let mut all = serde_json::to_string(&self.people(profile)?).unwrap_or_default();
        let skyrim = match own.kind {
            "looks" => self.selected_game()?.and_then(|game| game.runtime),
            _ => None,
        };
        all += &looks::edition(own.program.find(), skyrim.as_deref());
        Ok(reads.map(|reads| hex(Sha256::new().chain_update(reads).chain_update(all))))
    }
    /// What a tool is about to work with. `saw` keeps it, once that went well.
    pub(crate) fn sees(&self, profile: &str, own: &Own) -> Result<Option<String>> {
        self.reads_of(profile, own, &mut None)
    }
    /// Also if nothing had to change, a tool has now seen all this. Until its result is in the
    /// profile, `made` is none.
    pub(crate) fn saw(
        &self,
        profile: &str,
        own: &Own,
        reads: Option<&str>,
        made: Option<&str>,
    ) -> Result<()> {
        if let Some(reads) = reads {
            let sql = "INSERT OR REPLACE INTO seen VALUES(?1,?2,?3,?4)";
            self.0
                .execute(sql, params![profile, own.kind, reads, made])?;
        }
        Ok(())
    }

    /// Says that results are out of date, if the profile is in the game. Else the deployment does
    /// it anyway.
    pub(crate) fn update_due(&mut self, target: &Target) -> Result<Option<Problem>> {
        if !self.deployment_state()?.has(target) || self.is_trial(&target.id)? {
            return Ok(None);
        }
        let (mut makes, mut basis) = (Vec::new(), None);
        for (own, program) in OWN.iter().zip(programs()) {
            if program.is_some() && self.due(&target.id, own, &mut basis)?.is_some() {
                makes.push(own.makes);
            }
        }
        let names = match &*makes {
            [] => return Ok(None),
            [one] => (*one).to_owned(),
            [first @ .., last] => format!("{} and {last}", first.join(", ")),
        };
        Ok(Some(Problem {
            key: "OUTDATED_OUTPUT:own".into(),
            level: "warning",
            title: format!("The {names} are out of date"),
            text: "Mods or Atrium changed since they were made. Update makes them again and deploys them."
                .into(),
            fix: Some("update"),
            ..Problem::default()
        }))
    }

    /// Runs these tools with their saved lists, if they are in use and out of date, until one of them
    /// makes something else than before. The page does that again until nothing is left, so that it
    /// always knows the newest profile. That has to be deployed at the start. `confirmed` is the
    /// BodySlide that the user said yes to.
    pub(crate) fn update(
        &mut self,
        programs: Programs,
        target: &Target,
        build: Build,
        confirmed: Option<&Path>,
        progress: &mut unpack::Report<'_>,
    ) -> Result<Updated> {
        crate::check(&self.0, target)?;
        let (mut done, mut basis) = (Updated::default(), None);
        // A search for a mod compares the same results again and again.
        if self.is_trial(&target.id)? {
            return Ok(done);
        }
        for (own, program) in OWN.iter().zip(programs) {
            let Some(program) = program else { continue };
            let Some(due) = self.due(&target.id, own, &mut basis)? else {
                continue;
            };
            unpack::report(progress, "Updating", 0, 0)?;
            let kept = match own.kind {
                "outfits" => {
                    let made =
                        self.update_outfits(program, target, &due, build, confirmed, progress);
                    made.map(|(kept, lost, left)| {
                        (done.lost, done.left) = (lost, left);
                        kept
                    })
                }
                "clothing" => rules(&due.list)
                    .and_then(|rules| {
                        let last = due.list.made.as_deref();
                        self.renew_clothing(Some(program), target, &rules, last, progress)
                    })
                    .map(|(kept, news)| {
                        done.news = news;
                        Some(kept)
                    }),
                _ => rules(&due.list)
                    .and_then(|rules| self.keep_looks(Some(program), target, rules, progress))
                    .map(Some),
            };
            match kept {
                Ok(None) if done.left > 0 => return Ok(done),
                Ok(None) => {}
                Ok(Some(Kept { made, .. })) => {
                    let made = if made == Made::Nothing && due.list.made.is_some() {
                        self.keep_list(target, own, &due, progress)?
                    } else {
                        made
                    };
                    if matches!(made, Made::Added | Made::Updated) {
                        done.made = Some(own.makes);
                        return Ok(done);
                    }
                }
                // The page knows what to do about these.
                Err(failure) if ["CANCELLED", "STALE_PROFILE"].contains(&failure.code) => {
                    return Err(failure)
                }
                Err(Failure { message, .. }) => {
                    let mut off = false;
                    if let Some(id) = due.list.made {
                        off = self.is_stuck(target, &id)?;
                        if off {
                            self.turn_off(target, &id)?;
                        }
                    }
                    let makes = own.makes;
                    done.failed = Some(Broken {
                        makes,
                        message,
                        off,
                    });
                    return Ok(done);
                }
            }
        }
        Ok(done)
    }

    /// What is in the profile now, how many failed, and how many only BodySlide can build.
    fn update_outfits(
        &mut self,
        program: PathBuf,
        target: &Target,
        due: &Due,
        build: Build,
        confirmed: Option<&Path>,
        progress: &mut unpack::Report<'_>,
    ) -> Result<(Option<Kept>, usize, u64)> {
        let own = &OWN[0];
        let answers = Answers::saved(&due.list.text);
        let program = Some(program);
        let all = match self.outfits(program.clone(), target, &answers) {
            Ok(all) => all,
            // Nothing can be built any more, so there is nothing to do.
            Err(failure) if failure.code == "NO_SETS" => {
                let made = due.list.made.as_deref();
                self.saw(&target.id, own, Some(&due.reads), made)?;
                return Ok((None, 0, 0));
            }
            // Its window says why, and the button Update too.
            Err(_) if build == Build::Without => return Ok((None, 0, 0)),
            Err(failure) => return Err(failure),
        };
        if all.needed {
            let all = self.build_outfits(program, confirmed, target, &answers, progress)?;
            if build == Build::Yes && all.waiting() > 0 {
                return Ok((None, 0, all.waiting()));
            }
            // The user can have changed the profile during a long build.
            let sql = "SELECT revision FROM profiles WHERE id=?1";
            let revision = self.0.query_row(sql, [&target.id], |r| r.get(0))?;
            let id = target.id.clone();
            let kept = self.keep_outfits(&Target { id, revision }, progress)?;
            return Ok((Some(kept), all.failed(), all.waiting()));
        }
        let list = answers.list(&all);
        if list.as_bytes() == due.list.text {
            let made = due.list.made.as_deref();
            self.saw(&target.id, own, Some(&due.reads), made)?;
            return Ok((None, 0, 0));
        }
        // Clothes came that cannot be built, which the clothing tool wants to know.
        self.note_outfits(target, &list, &due.reads)?;
        Ok((Some(self.keep_outfits(target, progress)?), 0, 0))
    }

    /// Leaves only the list in the mod of a tool if nobody gets anything now. So the tool goes on as
    /// soon as the mods for that are back.
    fn keep_list(
        &mut self,
        target: &Target,
        own: &Own,
        due: &Due,
        progress: &mut unpack::Report<'_>,
    ) -> Result<Made> {
        let (_folder, files) = only_list(own, &due.list.text)?;
        let _guard = library::wait(&self.1, progress)?;
        let kept = self.keep_files(target, own.subject, files, progress)?;
        self.saw(&target.id, own, Some(&due.reads), kept.on())?;
        Ok(kept.made)
    }

    /// Whether Skyrim would not start because of a plugin in this version.
    fn is_stuck(&mut self, target: &Target, id: &str) -> Result<bool> {
        let request = Inspect {
            target: target.clone(),
            draft: None,
        };
        let Some(analysis) = self.inspect(request, None)?.analysis else {
            return Ok(false);
        };
        let order = self.load_order(&target.id, &analysis)?;
        let mut own = order
            .iter()
            .filter(|plugin| plugin.variant_id.as_deref() == Some(id));
        Ok(own.any(|p| p.enabled && (p.problem.is_some() || !p.missing.is_empty())))
    }

    fn turn_off(&mut self, target: &Target, id: &str) -> Result<()> {
        let mut rows = read_rows(&self.0, &target.id)?;
        for row in rows.iter_mut().filter(|row| row.variant_id == id) {
            row.enabled = false;
        }
        let mut policy = priority::read(&self.0, &target.id)?;
        policy.overrides.retain(|_, own| own != id);
        let sql = "SELECT selected_id FROM settings";
        let open: Option<String> = self.0.query_row(sql, [], |r| r.get(0))?;
        self.execute(Action::Save {
            target: target.clone(),
            rows,
            policy: Some(policy),
        })?;
        // Saving a profile opens it, but the user can be in another one.
        select(&self.0, open.as_ref().unwrap_or(&target.id))
    }
}

fn rules<T: serde::de::DeserializeOwned>(list: &List) -> Result<T> {
    serde_json::from_slice(&list.text).map_err(|_| {
        Failure::new(
            "DAMAGED_LIST",
            "Its saved list is damaged. Open its window and save it again.",
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        health::SHAPES,
        helper::stand_in,
        plugins::tests::{plugin, World},
    };
    use serde_json::{json, Value};

    const SETS: &str = "CalienteTools/BodySlide/SliderSets";
    const CLOTHES: &str = "~Atrium clothing_DISTR.ini";
    const LOOKS: &str = "SKSE/Plugins/AtriumLooks.txt";

    fn deploy(world: &mut World) {
        let target = Some(world.target());
        let plan = world.store.preview_deployment(target, |_| true).unwrap();
        assert_eq!(plan.blockers.len(), 0, "{:?}", plan.blockers);
        world.store.apply_deployment(&plan.id, |_| true).unwrap();
    }
    fn data(world: &World) -> PathBuf {
        world.dir.path().join("Skyrim Special Edition/Data")
    }
    fn read(world: &World, file: &str) -> String {
        fs::read_to_string(data(world).join(file)).unwrap()
    }
    fn all() -> Programs {
        OWN.map(|own| stand_in(own.program.file))
    }
    /// A mod with clothes that BodySlide can build.
    fn clothes(world: &mut World, name: &str) -> String {
        let mesh = format!("meshes/{name}/robe_1.nif");
        let set = format!("{SETS}/{name}.osp");
        let own = plugin(0, &["Skyrim.esm"]);
        let files: [(&str, &[u8]); 3] = [
            (&mesh, b"of the mod"),
            (&set, mesh.as_bytes()),
            (&format!("{name}.esp"), &own),
        ];
        world.add(name, &files)
    }
    /// A profile in the game that uses all three tools with the lists of somebody else.
    fn world() -> World {
        let mut world = World::new();
        world.choose_game(&[("Data/Skyrim.esm", &plugin(1, &[]))]);
        world.store.choose_game().unwrap();
        let needs: [(&str, &[u8]); 3] = [
            ("CalienteTools/BodySlide/BodySlide x64.exe", b"made up"),
            ("SKSE/Plugins/po3_SpellPerkItemDistributor.dll", b"made up"),
            ("SKSE/Plugins/skee64.dll", b"made up"),
        ];
        world.add("Needs", &needs);
        clothes(&mut world, "Silk");
        let outfits = json!({ "bodies": ["3BA"], "presets": ["3BA=Mine"] });
        let guards = json!({ "groups": ["Guards"] });
        let clothing = json!({
            "rules": [{ "name": "Guards", "who": guards, "mods": ["*"], "kinds": [] }],
            "clothes": {}
        });
        let looks = json!({
            "rules": [{ "name": "Guards", "presets": ["Slim"], "skins": ["*"], "paints": [] }]
        });
        let lists = [
            ("outfits", outfits),
            ("clothing", clothing),
            ("looks", looks),
        ];
        let lists =
            lists.map(|(kind, list)| (format!("Atrium lists/{kind}.json"), list.to_string()));
        let lists = lists
            .each_ref()
            .map(|(name, list)| (&**name, list.as_bytes()));
        world.add("Setup", &lists);
        deploy(&mut world);
        world
    }
    fn step(world: &mut World, programs: Programs, build: Build) -> Value {
        let target = world.target();
        let bodyslide = world.store.outfits_start(&target).unwrap();
        let yes = (build == Build::BodySlide).then_some(&*bodyslide);
        let done = world
            .store
            .update(programs, &target, build, yes, &mut |_| true);
        let done = json!(done.unwrap());
        world.rows = read_rows(&world.store.0, &target.id).unwrap();
        let sql = "SELECT revision FROM profiles WHERE id='default'";
        let now: i64 = world.store.0.query_row(sql, [], |r| r.get(0)).unwrap();
        (target.revision..now).for_each(|_| world.saved());
        done
    }
    /// All steps, as the page does them: what was made, and the last answer.
    fn update(world: &mut World, programs: Programs, build: Build) -> (Vec<String>, Value) {
        let mut made = Vec::new();
        loop {
            let done = step(world, programs.clone(), build);
            match done["made"].as_str() {
                Some(name) => made.push(name.to_owned()),
                None => return (made, done),
            }
            assert!(made.len() <= OWN.len(), "{made:?}");
        }
    }
    fn due(world: &World) -> Vec<&'static str> {
        let mut basis = None;
        let own = OWN.iter().filter(|own| {
            let due = world.store.due("default", own, &mut basis);
            due.unwrap().is_some()
        });
        own.map(|own| own.makes).collect()
    }

    #[test]
    fn one_new_mod_is_in_every_result_after_one_update() {
        let all_made = ["outfits", "clothes", "looks"];
        let mut world = world();
        assert_eq!(due(&world), all_made);
        // Without a program there is nothing to do.
        let none = update(&mut world, Default::default(), Build::Yes);
        assert_eq!(none.0, [""; 0]);
        let (made, done) = update(&mut world, all(), Build::Yes);
        assert_eq!(
            (&*made, &done["failed"]),
            (&all_made.map(String::from)[..], &Value::Null)
        );
        // Not even before the deployment, and not after it.
        assert_eq!(due(&world), [""; 0]);
        deploy(&mut world);
        assert_eq!(due(&world), [""; 0]);

        clothes(&mut world, "Wool");
        deploy(&mut world);
        assert_eq!(due(&world), all_made);
        assert_eq!(step(&mut world, all(), Build::Yes)["news"], Value::Null);
        // The second guard is another record of the first.
        let done = step(&mut world, all(), Build::Without);
        assert_eq!(done["news"], json!({ "mods": ["Wool"], "people": 1 }));
        assert_eq!(update(&mut world, all(), Build::Without).0, ["looks"]);
        deploy(&mut world);
        assert_eq!(read(&world, "meshes/wool/robe_1.nif"), "Mine: Wool");
        assert!(read(&world, CLOTHES).contains("Silk.esp, Wool.esp"));
        assert!(read(&world, LOOKS).contains("Wool"));
        assert_eq!(due(&world), [""; 0]);
        assert_eq!(update(&mut world, all(), Build::Yes).0, [""; 0]);
        // A mod that none of them cares about is no reason.
        world.add("Music", &[("music/song.xwm", b"made up")]);
        deploy(&mut world);
        assert_eq!(due(&world), [""; 0]);
        // Our part for the game comes and goes with the version of Skyrim, but not with each update.
        let game = world.store.selected_game().unwrap().unwrap().folder;
        let skyrim = Path::new(&game).join("SkyrimSE.exe");
        for (version, makes) in [
            ([1, 6, 1170], &[][..]),
            ([1, 7, 104], &[]),
            ([1, 6, 640], &["looks"]),
        ] {
            fs::write(&skyrim, crate::launcher::fixture_of(version)).unwrap();
            assert_eq!(due(&world), makes, "{version:?}");
        }
    }

    /// Only the newest version of each result stays, and what the user had decided for the others.
    #[test]
    fn a_profile_from_before_has_its_results_made_again() {
        let mut world = world();
        let made = |world: &World| {
            let ids = world.rows.iter().map(|row| row.variant_id.clone());
            ids.filter(|id| id.starts_with(crate::runs::MADE))
                .collect::<Vec<_>>()
        };
        let there = |world: &World| {
            let sql = "SELECT COUNT(*) FROM variants WHERE id LIKE 'made-%'";
            let count: i64 = world.store.0.query_row(sql, [], |r| r.get(0)).unwrap();
            count
        };
        update(&mut world, all(), Build::Yes);
        deploy(&mut world);
        let first = made(&world);
        assert_eq!((first.len(), there(&world)), (3, 3));
        let sql = "SELECT MAX(id) FROM events WHERE kind='profile'";
        let then = world.store.2.db().query_row(sql, [], |r| r.get(0)).unwrap();

        // Now the user chooses something else in each window.
        let list = |text: Value| List {
            text: text.to_string().into_bytes(),
            made: None,
        };
        let outfits = json!({ "bodies": ["3BA"], "presets": ["3BA=Other"] });
        let clothing = json!({ "rules": [{ "name": "All guards", "who": { "groups": ["Guards"] }, "mods": ["*"], "kinds": [] }], "clothes": {} });
        let looks = json!({ "rules": [{ "name": "Guards", "presets": ["Slim"], "skins": [], "paints": [] }] });
        let [program, clothier, painter] = all();
        let answers = Answers::saved(outfits.to_string().as_bytes());
        let target = world.target();
        let store = &mut world.store;
        store
            .build_outfits(program, None, &target, &answers, &mut |_| true)
            .unwrap();
        store.keep_outfits(&target, |_| true).unwrap();
        world.saved();
        let (target, chosen) = (world.target(), rules(&list(clothing)).unwrap());
        let kept = world
            .store
            .keep_clothing(clothier, &target, &chosen, &mut |_| true);
        assert_eq!(kept.unwrap().made, Made::Updated);
        world.saved();
        let (target, chosen) = (world.target(), rules(&list(looks)).unwrap());
        let kept = world
            .store
            .keep_looks(painter, &target, chosen, &mut |_| true);
        assert_eq!(kept.unwrap().made, Made::Updated);
        world.saved();
        world.rows = read_rows(&world.store.0, "default").unwrap();
        deploy(&mut world);
        let second = made(&world);
        assert!(second.iter().all(|id| !first.contains(id)));
        assert_eq!((second.len(), there(&world)), (3, 3));

        let (target, event) = (world.target(), Some(then));
        let profile_id = target.id.clone();
        let moment = crate::history::Moment { profile_id, event };
        let back = world.store.restore_profile(target, &moment).unwrap();
        assert_eq!((back.missing.len(), back.newer.len()), (0, 0));
        world.rows.clone_from(&back.workspace.profiles[0].rows);
        world.saved();
        deploy(&mut world);
        assert_eq!(due(&world), ["outfits", "clothes", "looks"]);
        update(&mut world, all(), Build::Without);
        deploy(&mut world);
        // They are the same again, file by file.
        assert_eq!(made(&world), first);
        assert_eq!(there(&world), 3);
        assert_eq!(due(&world), [""; 0]);
    }

    #[test]
    fn what_only_bodyslide_builds_waits_for_a_yes() {
        let mut world = world();
        clothes(&mut world, "Odd");
        deploy(&mut world);
        // Nothing is kept yet, so that the last build stays the one to go back to.
        let first = step(&mut world, all(), Build::Yes);
        assert_eq!((&first["made"], &first["lost"]), (&Value::Null, &json!(0)));
        assert_eq!(first["left"], 1);
        assert_eq!(due(&world), ["outfits", "clothes", "looks"]);
        // Without it all others are in the profile, and nobody looks again before a change.
        let done = step(&mut world, all(), Build::Without);
        assert_eq!(
            (&done["made"], &done["left"]),
            (&json!("outfits"), &json!(1))
        );
        assert_eq!(due(&world), ["clothes", "looks"]);
        update(&mut world, all(), Build::Without);
        deploy(&mut world);
        let odd = "meshes/odd/robe_1.nif";
        assert_eq!(read(&world, "meshes/silk/robe_1.nif"), "Mine: Silk");
        assert_ne!(read(&world, odd), "Mine: Odd");

        clothes(&mut world, "Wool");
        deploy(&mut world);
        step(&mut world, all(), Build::Yes);
        let made = &step(&mut world, all(), Build::BodySlide)["made"];
        assert_eq!(made, "outfits");
        deploy(&mut world);
        assert_eq!(read(&world, odd), "Mine: Odd");
    }

    #[test]
    fn if_one_fails_those_after_it_wait_and_keep_what_they_have() {
        let mut world = world();
        let silk = world.rows[1].variant_id.clone();
        update(&mut world, all(), Build::Yes);
        deploy(&mut world);
        let before = (read(&world, CLOTHES), read(&world, LOOKS));
        clothes(&mut world, "Wool");
        // The one for clothes refuses, so nobody asks the one for looks.
        let mut programs = all();
        programs[2] = Some("this would fail in another way".into());
        let odd = world.add("Odd", &[("refuse", b"")]);
        deploy(&mut world);
        let (made, done) = update(&mut world, programs, Build::Yes);
        assert_eq!(made, ["outfits"]);
        let failed =
            json!({ "makes": "clothes", "message": "There is a file refuse.", "off": false });
        assert_eq!(done["failed"], failed);
        deploy(&mut world);
        assert_eq!((read(&world, CLOTHES), read(&world, LOOKS)), before);
        assert_eq!(due(&world), ["clothes", "looks"]);

        // The last clothes need a mod that is gone, so Skyrim would not start with them.
        let gone = world.rows.iter_mut().find(|row| row.variant_id == silk);
        gone.unwrap().enabled = false;
        world.save();
        deploy(&mut world);
        let (made, done) = update(&mut world, all(), Build::Without);
        assert_eq!(made, ["outfits"]);
        assert_eq!(done["failed"]["off"], true);
        deploy(&mut world);
        assert!(!data(&world).join(CLOTHES).exists());
        // The list of the setup is still there, so they come back as soon as that works.
        world.rows.retain(|row| row.variant_id != odd);
        world.save();
        deploy(&mut world);
        assert_eq!(
            update(&mut world, all(), Build::Without).0,
            ["clothes", "looks"]
        );
        deploy(&mut world);
        assert!(read(&world, CLOTHES).contains("Wool.esp"));
    }

    #[test]
    fn the_list_stays_while_nobody_gets_anything() {
        let mut world = world();
        update(&mut world, all(), Build::Yes);
        // Without the mod with settings, only the own mods have the lists.
        let setup = world.rows[2].clone();
        world.rows.remove(2);
        let silk = world.rows[1].clone();
        world.rows[1].enabled = false;
        world.save();
        deploy(&mut world);
        let done = step(&mut world, all(), Build::Without);
        assert_eq!(done["made"], "clothes");
        assert_eq!(done["news"], json!({ "mods": [], "people": 0 }));
        update(&mut world, all(), Build::Without);
        deploy(&mut world);
        assert!(!data(&world).join(CLOTHES).exists());
        assert!(data(&world).join(clothing::LIST).exists());
        assert!(!due(&world).contains(&"clothes"));
        // It looks again after a change, but there is still nothing to deploy.
        world.add("More", &[("More_DISTR.ini", b"made up")]);
        deploy(&mut world);
        assert!(due(&world).contains(&"clothes"));
        let (made, _) = update(&mut world, all(), Build::Without);
        assert!(!made.contains(&"clothes".to_owned()), "{made:?}");
        // Now somebody gets something again, and nobody had to open a window for that.
        world.rows[1] = silk;
        world.save();
        deploy(&mut world);
        let (made, _) = update(&mut world, all(), Build::Without);
        assert!(made.contains(&"clothes".to_owned()), "{made:?}");
        deploy(&mut world);
        assert!(read(&world, CLOTHES).contains("Silk.esp"));
        assert!(world
            .rows
            .iter()
            .all(|row| row.variant_id != setup.variant_id));
    }

    #[test]
    fn a_list_without_rules_is_done_after_one_look() {
        let mut world = world();
        update(&mut world, all(), Build::Yes);
        let none = br#"{ "rules": [], "clothes": {} }"#;
        let setup = [("Atrium lists/clothing.json", &none[..])];
        world.add("Later", &setup);
        // The last clothes go with their list, and the empty one counts now.
        let id = world
            .store
            .list_of("default", &OWN[1])
            .unwrap()
            .unwrap()
            .made;
        let target = world.target();
        world.store.turn_off(&target, &id.unwrap()).unwrap();
        world.saved();
        world.rows = read_rows(&world.store.0, "default").unwrap();
        deploy(&mut world);
        assert!(due(&world).contains(&"clothes"));
        let (made, done) = update(&mut world, all(), Build::Without);
        assert!(!made.contains(&"clothes".to_owned()), "{made:?}");
        assert_eq!(done["failed"], Value::Null);
        assert_eq!(due(&world), [""; 0]);
    }

    #[test]
    fn people_shapes_and_copies_count_but_no_trial() {
        let mut world = world();
        update(&mut world, all(), Build::Yes);
        deploy(&mut world);
        // A copy has the same results, so it needs no new ones.
        let copy = Action::Create {
            name: "Copy".into(),
            source: Some(world.target()),
        };
        let copy = world.store.execute(copy).unwrap().selected_id.unwrap();
        let mut basis = None;
        for own in &OWN {
            assert!(world.store.due(&copy, own, &mut basis).unwrap().is_none());
        }
        // Whom the user leaves alone matters to clothes and looks, but no outfit changes for that.
        let first = vec!["0xFirst~Guards.esp".to_owned()];
        let never = |world: &World, on| {
            let store = &world.store;
            store.never_change("default", first.clone(), on).unwrap();
        };
        never(&world, true);
        assert_eq!(due(&world), ["clothes", "looks"]);
        assert_eq!(
            update(&mut world, all(), Build::Without).0,
            ["clothes", "looks"]
        );
        assert_eq!(due(&world), [""; 0]);
        deploy(&mut world);

        // With the part in the game for shapes, outfits have to be those of the plain body, and
        // looks need it.
        world.add("Shapes", &[(SHAPES[0], b"made up")]);
        deploy(&mut world);
        assert_eq!(due(&world), ["outfits", "looks"]);
        update(&mut world, all(), Build::Yes);
        assert_eq!(due(&world), [""; 0]);

        // A search for a mod compares results that nobody makes again meanwhile.
        never(&world, false);
        clothes(&mut world, "Wool");
        deploy(&mut world);
        let sql = "INSERT INTO searches VALUES('default','{}')";
        world.store.0.execute(sql, []).unwrap();
        assert_eq!(update(&mut world, all(), Build::Yes).0, [""; 0]);
        world.store.0.execute("DELETE FROM searches", []).unwrap();
        assert_eq!(
            update(&mut world, all(), Build::Yes).0,
            ["outfits", "clothes", "looks"]
        );
    }
}
