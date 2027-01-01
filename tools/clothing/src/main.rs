//! Rules for which NPC wears what. SPID does the work in the game, this writes its file.
mod check;
mod choices;
mod colours;
mod combine;
mod covers;
mod draw;
mod everyone;
mod fit;
mod general;
mod groups;
mod kinds;
mod leaders;
#[cfg(test)]
#[path = "../tests/made_nif/mod.rs"]
mod made_nif;
mod mesh;
mod model;
mod names;
mod person;
mod picture;
mod played;
mod rules;
mod shops;
mod skypatcher;
mod spid;
mod suits;
mod tags;
mod texture;
mod types;
mod warm;
mod why;

use atrium_plugins::{Data, Game, Id};
use general::General;
use kinds::Kinds;
use rules::{Others, Rules, plan};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap};
use std::fs::File;
use std::io::BufReader;
use std::path::Path;
use std::process::ExitCode;
use std::{env, fs, io};

const HELP: &str = "\
atrium-clothing choices <Data folder> <plugins.txt>
atrium-clothing names   <Data folder> <plugins.txt>
atrium-clothing check   <Data folder> <plugins.txt>
atrium-clothing why     <Data folder> <plugins.txt> <NPC>
atrium-clothing plan    <Data folder> <plugins.txt> <rules.json>
atrium-clothing write   <Data folder> <plugins.txt> <rules.json> <output folder>
atrium-clothing picture <Data folder> <plugins.txt> <outfit or piece> ... <output folder>
atrium-clothing model   <Data folder> <plugins.txt> <men|women> <outfit or piece>
atrium-clothing played  <po3_SpellPerkItemDistributor.log>

--over <file>  Files that are not deployed yet and count instead of those in Data, for `choices`,
               `names`, `why`, `plan`, `write`, `picture` and `model`. Each line has the path in
               Data, a tab, and where the file is, or nothing if it will be gone.
--tags <file>  What the user says about the work and the standing of people, for `choices` and `why`. It
               is the same as `people.tags` in the rules.
--colours <file>  Where `plan` and `write` keep the colours of clothes that they combine, and how much
               clothes cover, so that the next time is faster. It need not be there.

`choices` prints what a rule can name: groups of people, types of clothes, mods with clothes, outfits,
pieces, factions, races, NPCs and plugins. In the rules, `general` says how many of 100 women and men
wear each type, for all whom no rule is about. `names` prints what the things of each mesh are
called in the game, by the path of the mesh without its ending, with their type, for whom they are
made, and how many people have them on. `plan` prints who gets what, who
does not and why, and changes nothing. `write` prints the same and writes the
files for SPID into the output folder. If a rule combines single pieces, a small plugin with the
outfits comes with them. `check` prints which rules of all mods do nothing: files
of SPID, KID, Base Object Swapper, AnimObject Swapper, Crafting Recipe Distributor and SkyPatcher.
`why` prints which mods and lines decide what an NPC wears, now that all files are installed.
`picture` draws clothes in their colours into small PNG files
and prints their names, for men and for women. It is the empty garment and never shows a body, and
there is none of what is no clothing at all. One with the same name in the folder is still right and
stays. With `@` and a file, that file has a thing in each line. `model` prints the shapes and the
textures of one thing, to show it in 3D, with the same limits. For both, a thing can also be a mesh
by its path in Data, such as `meshes\\armor\\knights\\BlackBoots`. `played` prints what happened when
Skyrim ran last, from the log of SPID: how many people got something, and what to repair. All of it
is JSON.

Only adults are ever dressed. Children, and all who may be children, are left out.";

fn main() -> ExitCode {
    let args: Vec<_> = env::args().skip(1).collect();
    let args: Vec<_> = args.iter().map(String::as_str).collect();
    match run(&args) {
        Ok(json) => {
            println!("{json}");
            ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: &[&str]) -> Result<String, String> {
    if let ["played", log] = *args {
        let log = Path::new(log);
        let played = File::open(log).and_then(|file| played::played(BufReader::new(file)));
        return json(&played.map_err(error(log))?);
    }
    let mut args = args.to_vec();
    let mut file = |what: &str| match args.iter().position(|arg| *arg == what) {
        None => Ok(None),
        // `check` is about what the programs of others read in the game.
        Some(at) if at + 1 == args.len() || args[0] == "check" => Err(HELP),
        Some(at) => Ok(args.drain(at..at + 2).next_back()),
    };
    let (over, colours) = (file("--over")?, file("--colours")?);
    let corrections = file("--tags")?.map(Path::new);
    if let ["picture", data, plugins, things @ .., output] = &*args
        && !things.is_empty()
    {
        // Hundreds of them are too long for a command on Windows.
        let list;
        let mut things = things.to_vec();
        if let Some(file) = things[0].strip_prefix('@').map(Path::new) {
            list = fs::read_to_string(file).map_err(error(file))?;
            things = list.lines().collect();
        }
        let data = open(data, over)?;
        let game = Game::read(&data, Path::new(plugins)).map_err(|e| e.to_string())?;
        let output = Path::new(output);
        return json(&picture::pictures(&game, &data, &things, output).map_err(error(output))?);
    }
    if let ["model", data, plugins, sex @ ("men" | "women"), thing] = *args {
        let data = open(data, over)?;
        let game = Game::read(&data, Path::new(plugins)).map_err(|e| e.to_string())?;
        let model = model::model(&game, &data, sex == "women", thing);
        return match model.map_err(error(&data.folder))? {
            Ok(model) => json(&model),
            Err(why) => json(&BTreeMap::from([("why", why)])),
        };
    }
    let is = |what| args.first() == Some(&what);
    let (check, names, why) = (is("check"), is("names"), is("why"));
    let (data, plugins, rules, output) = match *args {
        ["choices" | "names" | "check", data, plugins] | ["why", data, plugins, _] => {
            (data, plugins, None, None)
        }
        ["plan", data, plugins, rules] => (data, plugins, Some(rules), None),
        ["write", data, plugins, rules, output] => (data, plugins, Some(rules), Some(output)),
        _ => return Err(HELP.into()),
    };
    let data = open(data, over)?;
    // The rules of others can name everything.
    let game = Game::read_everything(&data, Path::new(plugins));
    let mut game = game.map_err(|e| e.to_string())?;
    if game.plugins.is_empty() {
        // An empty file would replace the one that is there.
        return Err("There is no active plugin in the Data folder.".into());
    }
    if check {
        return json(&check::check(&game, &data.folder).map_err(error(&data.folder))?);
    }
    game.look_for_meshes(&data).map_err(error(&data.folder))?;
    let version = check::version_of_spid(&data).map_err(error(&data.folder))?;
    let others = |game: &Game| -> Result<_, String> {
        Ok(Others {
            spid: spid::read(game, &data, why || names).map_err(error(&data.folder))?,
            skypatcher: skypatcher::read(game, &data).map_err(error(&data.folder))?,
            dice: version >= Some([7, 3, 0]),
            shares: spid::shares(game, &data).map_err(error(&data.folder))?,
        })
    };
    if names {
        return json(&names::names(&game, &others(&game)?));
    }
    let said = |corrections: &tags::Corrections| match corrections.is_empty() {
        true => HashMap::new(),
        false => {
            let records = person::several_records(&game, game.adults());
            tags::said(&game, corrections, &records)
        }
    };
    let Some(rules) = rules.map(Path::new) else {
        let corrections = match corrections {
            Some(file) => {
                let text = fs::read_to_string(file).map_err(error(file))?;
                let wrong = |e| format!("{}: {e}", file.display());
                serde_json::from_str(&text).map_err(wrong)?
            }
            None => tags::Corrections::new(),
        };
        let (said, others) = (said(&corrections), others(&game)?);
        return match why {
            true => json(&why::why(&game, &others, args[3], &said)?),
            false => json(&choices::choices(&game, &others, &said)),
        };
    };
    let text = fs::read_to_string(rules).map_err(error(rules))?;
    // Atrium offers to clear the list only for a failure that starts with its place.
    let place = rules.display();
    let wrong = |e| format!("{place}: {e}");
    let written: serde_json::Value = serde_json::from_str(&text).map_err(wrong)?;
    let rules: Rules = serde_json::from_str(&text).map_err(wrong)?;
    let wrong = |rule: &&rules::Rule| !(1..=100).contains(&rule.chance);
    if let Some(rule) = rules.rules.iter().find(wrong) {
        let why = "has a chance that is not from 1 to 100";
        return Err(format!("{place}: The rule \"{}\" {why}.", rule.name));
    }
    if let Some(fault) = rules.general.as_ref().and_then(General::fault) {
        return Err(format!("{place}: {fault}"));
    }
    let (others, mut problems) = (others(&game)?, Vec::new());
    let mut kinds = Kinds::read(&game, &rules.clothes);
    kinds.meshes = fit::Meshes::read(&data, &mut problems);
    let turns = rules.turns.iter();
    kinds.turns = turns
        .filter_map(|(id, turn)| Some((game.find(id)?, *turn)))
        .collect();
    kinds.said = said(&rules.people.tags);
    let rules = everyone::expand(&game, rules, &others, &kinds, &mut problems);
    let colours = colours.map(Path::new);
    if rules.covered {
        let covering = covers::covering(&game, &data, &rules, &kinds, colours);
        kinds.covering = Some(covering.map_err(error(&data.folder))?);
    }
    let made = combine::make(&mut game, &data, &rules, &kinds, colours);
    let made = made.map_err(error(&data.folder))?;
    let mut plan = plan(&game, &rules, &kinds, &others, &made, problems);
    plan.gone = rules::gone(&game, &written["rules"]);
    if !plan.npcs.is_empty() {
        let fault = version.and_then(check::fault_of_spid);
        plan.problems.splice(0..0, fault);
    }
    for text in [&plan.first, &plan.last] {
        if spid::reaches_children(&game, text) {
            return Err(format!(
                "{place}: Nothing was written: a line could reach a child. Please report this."
            ));
        }
    }
    let changes = spid::changes(&game, &data, [&plan.first, &plan.last]);
    let name = |id: Id| rules::named(&game, id).name;
    plan.changes = changes.map_err(error(&data.folder))?.map(|all| {
        let all = all.into_iter();
        all.map(|(id, had)| (id, had.map(name))).collect()
    });
    let shops = match rules.sold && !plan.npcs.is_empty() {
        true => shops::lines(&game, &data, &kinds, &plan).map_err(error(&data.folder))?,
        false => Vec::new(),
    };
    plan.shops = rules.sold.then_some(shops.len());
    if let Some(output) = output.map(Path::new) {
        fs::create_dir_all(output).map_err(error(output))?;
        for (name, text) in [(spid::FIRST, &plan.first), (spid::LAST, &plan.last)] {
            let path = output.join(name);
            let text = format!("; Written by Atrium from your rules. Changes are lost.\n{text}");
            fs::write(&path, text).map_err(error(&path))?;
        }
        let path = output.join(shops::FILE);
        if !shops.is_empty() {
            let folder = path.parent().unwrap_or(output);
            fs::create_dir_all(folder).map_err(error(folder))?;
            let text = format!(
                "; Written by Atrium. Changes are lost.\n{}\n",
                shops.join("\n")
            );
            fs::write(&path, text).map_err(error(&path))?;
        } else if path.exists() {
            fs::remove_file(&path).map_err(error(&path))?;
        }
        let path = output.join(combine::PLUGIN);
        match &plan.plugin {
            Some(ours) => fs::write(&path, &ours.bytes).map_err(error(&path))?,
            // An old one may need a mod that is gone, and then the game does not start.
            None if path.exists() => fs::remove_file(&path).map_err(error(&path))?,
            None => (),
        }
    }
    json(&plan)
}

fn error(path: &Path) -> impl Fn(io::Error) -> String {
    let path = path.display().to_string();
    move |e| format!("{path}: {e}")
}

fn open(data: &str, over: Option<&str>) -> Result<Data, String> {
    match over.map(Path::new) {
        Some(list) => Data::over(data, list).map_err(error(list)),
        None => Ok(Data::new(data)),
    }
}

fn json(value: &impl Serialize) -> Result<String, String> {
    serde_json::to_string_pretty(value).map_err(|e| e.to_string())
}
