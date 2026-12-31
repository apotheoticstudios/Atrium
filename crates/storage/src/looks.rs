//! Rules for which NPC gets which shape of the body, skin and paint. The program `atrium-looks`
//! turns them into files for its engine in the game. It is not a part of Atrium. Without it, the
//! window for that is not there.
use crate::{
    clothing::{Files, Ready},
    helper::Helper,
    library,
    outfits::Kept,
    people::People,
    preview::data_path,
    unpack,
    update::OWN,
    Failure, Result, Store, Target,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{fs, path::PathBuf, thread};

pub(crate) const PROGRAM: Helper = Helper {
    file: "atrium-looks",
    called: "The program for looks",
    code: "LOOKS",
};
const MISSING: Failure = Failure::new(
    "NO_LOOKS_PROGRAM",
    "The program for the looks of NPCs is not beside Atrium.",
);
pub(crate) const SUBJECT: &str = "Looks";
/// The rules, in the mod with the looks. So a copy of a profile has them too.
pub(crate) const LIST: &str = "Atrium looks.json";

/// Only the program knows what is in the rules of the user, which count from top to bottom.
#[derive(Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Rules {
    /// Whoever gets nothing by a rule gets what fits.
    #[serde(default)]
    everybody: bool,
    rules: Vec<Value>,
    /// The shape of the own character.
    #[serde(default)]
    player: Option<String>,
    /// The record of the profile, only for the program and in the list.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    people: Option<People>,
}
impl Rules {
    fn is_empty(&self) -> bool {
        !self.everybody && self.rules.is_empty() && self.player.is_none()
    }
}

#[derive(Debug, Serialize)]
pub struct Looks {
    /// What is deployed is not what the rules give now.
    needed: bool,
    #[serde(flatten)]
    choices: Choices,
    /// None without rules.
    plan: Option<Plan>,
    /// The rules that the looks in the profile were made with.
    saved: Option<Rules>,
    people: People,
}
#[derive(Debug, Deserialize, Serialize)]
struct Choices {
    groups: Vec<Value>,
    presets: Vec<Value>,
    skins: Vec<Value>,
    paints: Vec<Value>,
}
#[derive(Debug, Deserialize, Serialize)]
struct Plan {
    rules: Vec<Value>,
    /// Mods without which the rules do nothing.
    needs: Vec<String>,
    problems: Vec<Value>,
    notes: Vec<String>,
    npcs: Vec<Person>,
}
#[derive(Debug, Deserialize, Serialize)]
struct Person {
    id: String,
    /// Of the same person, for a battle and so on.
    #[serde(default)]
    other_records: Vec<String>,
    name: String,
    /// The first of the groups that they are in. A program from before does not say it.
    #[serde(default)]
    group: Option<String>,
    shape: Option<String>,
    skin: Option<String>,
    paints: Vec<String>,
    /// From where it is, or why there is none.
    shape_by: String,
    skin_by: String,
}

impl Store {
    /// What the rules do with the mods that are deployed, and what they can name.
    pub(crate) fn looks(
        &mut self,
        program: Option<PathBuf>,
        target: &Target,
        mut rules: Rules,
    ) -> Result<Looks> {
        let people = self.people(&target.id)?;
        rules.people = Some(people.clone());
        let ready = self.ready_for(&PROGRAM, program.ok_or(MISSING)?, target, false)?;
        let (choices, written) = thread::scope(|scope| {
            let written = scope.spawn(|| write(&ready, &rules));
            let choices = ready.ask(ready.command("choices"));
            (choices, written.join())
        });
        let (plan, files) = written.unwrap_or_else(|panic| std::panic::resume_unwind(panic))?;
        let (needed, saved) = self.compare_made(target, SUBJECT, files, LIST)?;
        let saved = saved.map(|rules: Rules| Rules {
            people: None,
            ..rules
        });
        Ok(Looks {
            needed,
            choices: PROGRAM.parse(&choices?)?,
            plan,
            saved,
            people,
        })
    }

    /// Makes a mod of the files for these rules and turns it on in the profile, in place of the
    /// last one. If nobody gets anything, the caller has to turn that one off.
    pub(crate) fn keep_looks(
        &mut self,
        program: Option<PathBuf>,
        target: &Target,
        mut rules: Rules,
        progress: &mut unpack::Report<'_>,
    ) -> Result<Kept> {
        crate::check(&self.0, target)?;
        rules.people = Some(self.people(&target.id)?);
        let reads = self.sees(&target.id, &OWN[2])?;
        let ready = self.ready_for(&PROGRAM, program.ok_or(MISSING)?, target, true)?;
        let (plan, files) = write(&ready, &rules)?;
        let needs = plan.map(|plan| plan.needs.join(". ")).unwrap_or_default();
        if !needs.is_empty() {
            return Err(Failure {
                code: "LOOKS_NEED_MOD",
                message: format!("This is not in the game folder: {needs}.").into(),
            });
        }
        let _guard = library::wait(&self.1, progress)?;
        crate::check(&self.0, target)?;
        let kept = self.keep_files(target, SUBJECT, files, progress)?;
        self.saw(&target.id, &OWN[2], reads.as_deref(), kept.on())?;
        Ok(kept)
    }
}

/// Who gets what, and the files for it by their keys. None of these if nobody gets anything.
fn write(ready: &Ready, rules: &Rules) -> Result<(Option<Plan>, Files)> {
    if rules.is_empty() {
        return Ok(Default::default());
    }
    let [list, output] = [LIST, "output"].map(|name| ready.folder.path().join(name));
    let text = serde_json::to_vec(rules).map_err(|e| PROGRAM.failed(e.to_string()))?;
    fs::write(&list, text)?;
    let mut command = ready.command("write");
    command.arg(&list).arg(&output).arg("--json");
    // It ends with 2 if something is not right, and says what.
    let plan: Plan = PROGRAM.parse(&ready.ask_fine(&mut command, &[0, 2])?)?;
    let gets = |one: &Person| one.shape.is_some() || one.skin.is_some() || !one.paints.is_empty();
    let mut files = Files::new();
    if rules.player.is_some() || plan.npcs.iter().any(gets) {
        let made = atrium_scan::list(&output, |_| false, |_| true);
        let made = made.map_err(|failure| Failure {
            code: failure.code,
            message: failure.message,
        })?;
        let mut add = |name: String, file: PathBuf| {
            if let Some((path, key)) = data_path(&name) {
                files.insert(key, (path, file, name, false));
            }
        };
        for (inside, entries) in &made.folders {
            for entry in entries.iter().filter(|entry| !entry.link) {
                let name = format!("{inside}/{}", entry.name);
                let name = name.trim_start_matches('/').to_owned();
                let file = output.join(&name);
                add(name, file);
            }
        }
        add(LIST.to_owned(), list);
    }
    Ok((Some(plan), files))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        plugins::tests::{plugin, World},
        read_rows,
        runs::Made,
    };
    use serde_json::json;

    const TEXT: &str = "SKSE/Plugins/AtriumLooks.txt";
    const RACEMENU: &str = "SKSE/Plugins/skee64.dll";

    fn stand_in() -> Option<PathBuf> {
        crate::helper::stand_in("atrium-looks")
    }
    fn deploy(world: &mut World) {
        let target = Some(world.target());
        let plan = world.store.preview_deployment(target, |_| true).unwrap();
        assert_eq!(plan.blockers.len(), 0, "{:?}", plan.blockers);
        world.store.apply_deployment(&plan.id, |_| true).unwrap();
    }
    fn data(world: &World) -> PathBuf {
        world.dir.path().join("Skyrim Special Edition/Data")
    }
    /// Two mods with a skin, and RaceMenu.
    fn world() -> World {
        let mut world = World::new();
        world.choose_game(&[("Data/Skyrim.esm", &plugin(1, &[]))]);
        world.store.choose_game().unwrap();
        world.add("RaceMenu", &[(RACEMENU, b"made up")]);
        for name in ["Fair", "Rough"] {
            let file = format!("{name}.esp");
            world.add(name, &[(&file, &plugin(0, &["Skyrim.esm"]))]);
        }
        deploy(&mut world);
        world
    }
    fn rules(rules: Value) -> Rules {
        serde_json::from_value(rules).unwrap()
    }
    fn copy(of: &Rules) -> Rules {
        rules(json!(of))
    }
    fn guards() -> Rules {
        let guards = json!({ "name": "Guards", "presets": ["Slim"], "skins": ["*"], "paints": [] });
        rules(json!({ "rules": [guards] }))
    }
    fn ask(world: &mut World, rules: &Rules) -> Result<Value> {
        // The window can have an old revision.
        let target = Target {
            revision: 0,
            ..world.target()
        };
        Ok(json!(world.store.looks(
            stand_in(),
            &target,
            copy(rules)
        )?))
    }
    fn keep(world: &mut World, rules: &Rules) -> Result<Kept> {
        let target = world.target();
        let store = &mut world.store;
        let kept = store.keep_looks(stand_in(), &target, copy(rules), &mut |_| true)?;
        if matches!(kept.made, Made::Added | Made::Updated) {
            world.rows = read_rows(&world.store.0, &target.id).unwrap();
            world.saved();
        }
        Ok(kept)
    }

    #[test]
    fn rules_become_a_mod_with_looks() {
        let mut world = world();
        let none = ask(&mut world, &Rules::default()).unwrap();
        assert_eq!(
            (&none["needed"], &none["plan"], &none["saved"]),
            (&json!(false), &Value::Null, &Value::Null)
        );
        assert_eq!(none["groups"][1], json!({ "name": "Farmers", "npcs": 2 }));
        assert_eq!(none["skins"][1]["name"], "Rough");

        let all = ask(&mut world, &guards()).unwrap();
        assert_eq!(all["needed"], true);
        let first = json!({
            "id": "0xFirst~Guards.esp", "other_records": ["0xSecond~Guards.esp"],
            "name": "First of the Guards", "group": "Guards", "shape": "Slim", "shape_by": "by a rule",
            "skin": "Fair, Rough", "skin_by": "by a rule", "paints": []
        });
        assert_eq!(all["plan"]["npcs"][0], first);
        // Only looking changes nothing.
        assert_eq!(read_rows(&world.store.0, "default").unwrap(), world.rows);

        let kept = keep(&mut world, &guards()).unwrap();
        assert_eq!((&*kept.name, kept.made), ("Looks Output", Made::Added));
        deploy(&mut world);
        let text = fs::read_to_string(data(&world).join(TEXT)).unwrap();
        assert!(text.contains("Fair, Rough"), "{text}");
        // A copy of the profile has no rules in its window yet, but the mod knows them.
        let copy = ask(&mut world, &Rules::default()).unwrap();
        assert_eq!(copy["saved"], json!(guards()));
        assert_eq!(ask(&mut world, &guards()).unwrap()["needed"], false);
        assert_eq!(keep(&mut world, &guards()).unwrap().made, Made::Same);

        // Other rules, or other mods, take the place of the last ones.
        let everybody = rules(json!({ "everybody": true, "rules": [] }));
        assert_eq!(ask(&mut world, &everybody).unwrap()["needed"], true);
        assert_eq!(keep(&mut world, &everybody).unwrap().made, Made::Updated);
        assert_eq!(world.rows.len(), 4);
        world.rows[1].enabled = false;
        world.save();
        deploy(&mut world);
        assert_eq!(ask(&mut world, &everybody).unwrap()["needed"], true);
        assert_eq!(keep(&mut world, &everybody).unwrap().made, Made::Updated);
    }

    #[test]
    fn who_never_changes_belongs_to_the_profile() {
        let mut world = world();
        let nobody = json!({ "never": [], "followers": false });
        assert_eq!(ask(&mut world, &guards()).unwrap()["people"], nobody);
        keep(&mut world, &guards()).unwrap();
        deploy(&mut world);
        assert_eq!(ask(&mut world, &guards()).unwrap()["needed"], false);

        let first = "0xFirst~Guards.esp";
        let both = || vec![first.to_owned(), "0xSecond~Guards.esp".to_owned()];
        let id = world.target().id;
        world.store.never_change(&id, both(), true).unwrap();
        world.store.followers_too(&id, true).unwrap();
        world
            .store
            .never_change(&id, both()[1..].to_vec(), false)
            .unwrap();
        let now = ask(&mut world, &guards()).unwrap();
        let people = json!({ "never": [first], "followers": true });
        assert_eq!((&now["people"], &now["needed"]), (&people, &json!(true)));
        let npcs = &now["plan"]["npcs"];
        assert_eq!(npcs[0]["shape"], Value::Null);
        assert_eq!(npcs[1]["shape"], "Slim");

        // The list has it for another PC, and the window does not get it as a rule.
        keep(&mut world, &guards()).unwrap();
        deploy(&mut world);
        let now = ask(&mut world, &guards()).unwrap();
        assert_eq!(now["needed"], false);
        assert_eq!(now["saved"], json!(guards()));
        let text = fs::read_to_string(data(&world).join(LIST)).unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&text).unwrap()["people"],
            people
        );
        world.store.0.execute("DELETE FROM people", []).unwrap();
        assert_eq!(ask(&mut world, &guards()).unwrap()["people"], people);

        // A copy of the profile has a record of its own.
        world.store.never_change(&id, both(), true).unwrap();
        let action = crate::Action::Create {
            name: "Copy".into(),
            source: Some(world.target()),
        };
        let copy = world.store.execute(action).unwrap().selected_id.unwrap();
        world.store.never_change(&id, both(), false).unwrap();
        assert_eq!(world.store.people(&copy).unwrap().never.len(), 2);
        assert_eq!(world.store.people(&id).unwrap().never.len(), 0);
    }

    #[test]
    fn the_card_says_what_is_saved_about_one_adult() {
        let mut world = world();
        let clothing = crate::helper::stand_in("atrium-clothing");
        let first = "0xFirst~Guards.esp";
        let card = |world: &mut World, clothing, looks, id| {
            let target = world.target();
            Ok::<_, Failure>(json!(world.store.person(clothing, looks, &target, id)?))
        };
        // Other mods and the game dress people without a list too.
        let before = card(&mut world, clothing.clone(), stand_in(), first).unwrap();
        assert_eq!(before["clothes"]["day"][0]["gives"]["name"], "Rags");
        assert_eq!(before["look"], Value::Null);
        // It is not deployed yet.
        keep(&mut world, &guards()).unwrap();
        let after = card(&mut world, clothing.clone(), stand_in(), first).unwrap();
        assert_eq!(after["clothes"], before["clothes"]);
        assert_eq!(after["look"]["shape"], "Slim");
        // What is pressed counts with the next save.
        let id = world.target().id;
        world
            .store
            .never_change(&id, vec![first.into()], true)
            .unwrap();
        let now = card(&mut world, None, stand_in(), first).unwrap();
        assert_eq!(
            (&now["clothes"], &now["look"]),
            (&Value::Null, &after["look"])
        );
        keep(&mut world, &guards()).unwrap();
        let now = card(&mut world, None, stand_in(), first).unwrap();
        assert_eq!(now["look"]["shape_by"], "you chose it");

        for (clothing, looks, code) in [
            (clothing.clone(), stand_in(), "CLOTHING"),
            (clothing, None, "CLOTHING"),
            (None, stand_in(), "LOOKS"),
        ] {
            let child = card(&mut world, clothing, looks, "0xChild~Guards.esp").unwrap_err();
            assert_eq!(child.code, code);
            assert!(child.message.contains("surely an adult"), "{child:?}");
        }
    }

    #[test]
    fn it_sees_mods_before_they_are_deployed() {
        let mut world = world();
        world.add("Oak", &[("Oak.esp", &plugin(0, &["Skyrim.esm"]))]);
        world.rows[1].enabled = false;
        world.save();
        let now = ask(&mut world, &guards()).unwrap();
        let skins = now["skins"].as_array().unwrap().iter();
        let names: Vec<_> = skins.map(|skin| skin["name"].as_str().unwrap()).collect();
        assert_eq!(names, ["Rough", "Oak"]);
        assert_eq!(now["plan"]["npcs"][0]["skin"], "Rough, Oak");
    }

    #[test]
    fn without_anybody_it_says_which_mod_to_turn_off() {
        let mut world = world();
        let player = rules(json!({ "rules": [], "player": "Slim" }));
        let kept = keep(&mut world, &player).unwrap();
        assert_eq!(kept.made, Made::Added);
        deploy(&mut world);
        let nobody = json!({ "name": "Guards", "presets": [], "skins": [], "paints": [] });
        for none in [Rules::default(), rules(json!({ "rules": [nobody] }))] {
            assert_eq!(ask(&mut world, &none).unwrap()["needed"], true);
            let now = keep(&mut world, &none).unwrap();
            assert_eq!((now.made, &now.id), (Made::Nothing, &kept.id));
        }
        // A paint alone is a look too.
        let paint = json!({ "name": "Guards", "presets": [], "skins": [], "paints": ["Leaf"] });
        let kept = keep(&mut world, &rules(json!({ "rules": [paint] }))).unwrap();
        assert_eq!(kept.made, Made::Updated);
    }

    #[test]
    fn it_says_why_nobody_can_have_a_look() {
        let mut world = world();
        let target = world.target();
        let gone = world.store.looks(None, &target, guards()).unwrap_err();
        assert_eq!(gone.code, "NO_LOOKS_PROGRAM");
        let refuse = data(&world).join("refuse");
        fs::write(&refuse, "").unwrap();
        let refused = ask(&mut world, &guards()).unwrap_err();
        let said = "There is a file refuse.";
        assert_eq!((refused.code, &*refused.message), ("LOOKS", said));
        fs::remove_file(refuse).unwrap();

        world.rows[0].enabled = false;
        world.save();
        deploy(&mut world);
        let need = "RaceMenu, which Atrium looks needs";
        let plan = &ask(&mut world, &guards()).unwrap()["plan"];
        assert_eq!(plan["needs"], json!([need]));
        assert_eq!(plan["problems"][0]["lines"], json!([need]));
        let refused = keep(&mut world, &guards()).unwrap_err();
        let said = format!("This is not in the game folder: {need}.");
        assert_eq!(
            (refused.code, &*refused.message),
            ("LOOKS_NEED_MOD", &*said)
        );
        // Taking the looks away needs no such mod.
        let kept = keep(&mut world, &Rules::default()).unwrap();
        assert_eq!(kept.made, Made::Nothing);

        let old = world.target();
        world.save();
        let store = &mut world.store;
        let stale = store.keep_looks(stand_in(), &old, guards(), &mut |_| true);
        assert_eq!(stale.unwrap_err().code, "STALE_PROFILE");
    }
}
