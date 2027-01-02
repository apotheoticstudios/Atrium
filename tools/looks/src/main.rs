//! Checks whether body, skin, skeleton and presets of adult NPCs fit together, and writes the
//! rules for them into files for our own engine, and for OBody NG and OSkin NG.
mod archives;
mod bodygen;
mod catalog;
mod check;
mod choices;
mod cloth;
mod clothes;
mod colours;
mod dice;
mod drawn;
mod figure;
mod files;
mod form;
mod general;
mod kinds;
mod list;
mod nif;
mod others;
mod paints;
mod pictures;
mod played;
mod presets;
mod racemenu;
mod rules;
mod shape_kind;
mod shapes;
mod shown;
mod size;
mod skins;
mod special;
mod why;
mod write;

use atrium_plugins::{Data, Game};
use catalog::Lists;
use files::Files;
use general::Item;
use list::{By, From, Look};
use others::Others;
use racemenu::{Off, Settings};
use rules::{Kept, Rule, Rules, Sex, Source, lists};
use serde::Serialize;
use shared::bodies::{self, Body, named_in};
use shared::bodies_of_preset;
use shared::project::{Preset, Project};
use skins::Skin;
use special::Special;
use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::{env, fs, io};

const HELP: &str = "\
atrium-looks check <Data folder> [--skin <name of the mod>]

Reads the bodies, skins, skeletons and presets, and says what does not fit. It changes nothing.

  --skin <name>  The mod with the skin, since only its name tells for which body it is.
                 Once for each

atrium-looks write <Data folder> <plugins.txt> <rules.json or --everybody> <output folder> [--json]

Writes who gets which shape, skin and paint into the output folder, from the rules: for the engine
Atrium looks, and for OBody NG and OSkin NG. Children, and all who may be children, are always left
out. Files of other mods are only read. If AtriumLooks.dll is beside this program, it goes there too.

  --everybody    No rules: each adult gets one of the presets and skins that fit
  --json         Says what it did as JSON, with what each adult gets

atrium-looks why <Data folder> <plugins.txt> <rules.json or --everybody> <NPC> [--json]

Says what this NPC gets and by which rule, or why nothing. It changes nothing.

atrium-looks choices <Data folder> [<plugins.txt>]

Prints the presets, skins and paints that a rule can name, as JSON, and with the list of plugins
also the groups of people. It says of which kind each one is, what decided that, and for whom it was
made. A rule can name a kind too, such as */athletic or */tattoos/dragons. It changes nothing.

atrium-looks picture <Data folder> <file with one texture on each line> <output folder>

Draws the textures of paints into small PNG files, and prints their names as JSON. `choices` names
the texture of each paint. One that is there and still right is not drawn again.

atrium-looks figures <Data folder> <shapes.json>
atrium-looks figure <Data folder> <shapes.json>

Says as JSON what each of these shapes looks like on the installed body, without its skin and in plain underwear:
a small picture, or with `figure` a model for a window that turns it. Where that body cannot be covered, it says the
outline for a plain dummy instead. The file is a list of them, each with its name, sex
and file as `choices` has them.

atrium-looks played <AtriumLooks.log>

Says as JSON what the part in the game did when Skyrim ran last. It changes nothing.

  --skins <file> For `write`, `why` and `choices`: the skins of single mods, one file on a line. The mod, a tab,
                 the path in Data, a tab, and where the file is, or nothing if it is the one there.
                 `write` then needs --json, and names what the output needs from them in `files`

  --mods <file>  For the same three: names the mods. Each line has a file in the Data folder, a tab, and the mod.
                 For whom a paint is and what it is often only stands in the name of its mod

  --over <file>  For each of them: files that are not deployed yet, one on a line. The path in Data,
                 a tab, and where the file is, or nothing if it will be gone

Ends with 0 if nothing is wrong, 1 after an error, 2 if something is certainly wrong.";

fn main() -> ExitCode {
    match run(env::args().skip(1)) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(2),
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

/// `false` if something is certainly wrong.
fn run(mut args: impl Iterator<Item = String>) -> Result<bool, String> {
    let (mut plain, mut skins, mut json) = (Vec::new(), Vec::new(), false);
    let (mut over, mut of_mods, mut mods) = (None, None, None);
    while let Some(arg) = args.next() {
        if arg == "--skin" {
            skins.push(args.next().ok_or(HELP)?);
        } else if arg == "--over" {
            over = Some(args.next().ok_or(HELP)?);
        } else if arg == "--skins" {
            of_mods = Some(PathBuf::from(args.next().ok_or(HELP)?));
        } else if arg == "--mods" {
            mods = Some(PathBuf::from(args.next().ok_or(HELP)?));
        } else if arg == "--json" {
            json = true;
        } else {
            plain.push(arg);
        }
    }
    let plain: Vec<_> = plain.iter().map(String::as_str).collect();
    let data = |folder: &str| match &over {
        Some(list) => Data::over(folder, Path::new(list)).map_err(named(list)),
        None => Ok(Data::new(folder)),
    };
    let lists = Lists {
        skins: of_mods.as_deref(),
        mods: mods.as_deref(),
    };
    let no_lists = skins.is_empty() && of_mods.is_none() && mods.is_none();
    match plain[..] {
        // Only a page puts the files of these skins into the mod.
        ["write", ..] if of_mods.is_some() && !json => Err(HELP.into()),
        ["write", folder, plugins, rules, output] if skins.is_empty() => {
            let rules = Some(rules).filter(|rules| *rules != "--everybody");
            let wanted = if json { For::Page } else { For::Folder };
            write(&data(folder)?, plugins, rules, lists, &wanted(output))
        }
        ["why", folder, plugins, rules, npc] if skins.is_empty() => {
            let rules = Some(rules).filter(|rules| *rules != "--everybody");
            let wanted = For::Npc(npc, json);
            write(&data(folder)?, plugins, rules, lists, &wanted)
        }
        _ if json => Err(HELP.into()),
        ["check", folder] => check(&data(folder)?, &skins),
        ["choices", folder, ref plugins @ ..] if skins.is_empty() && plugins.len() < 2 => {
            let plugins = plugins.first().map(Path::new);
            let data = data(folder)?;
            let choices = choices::choices(&data, plugins, lists);
            let mut choices = choices.map_err(named(folder))?;
            let engine = own_engine().is_some();
            let version = racemenu::game_version(&data);
            choices.no_paints = no_paints(version, engine);
            let json = serde_json::to_string(&choices).map_err(|e| e.to_string())?;
            println!("{json}");
            Ok(true)
        }
        ["picture", folder, list, output] if no_lists => {
            let list = fs::read_to_string(list).map_err(named(list))?;
            let textures: Vec<_> = list.lines().collect();
            let pictures = pictures::pictures(&data(folder)?, &textures, Path::new(output));
            let pictures = pictures.map_err(named(output))?;
            let json = serde_json::to_string(&pictures).map_err(|e| e.to_string())?;
            println!("{json}");
            Ok(true)
        }
        [what @ ("figures" | "figure"), folder, list] if no_lists => {
            let asks = fs::read(list).map_err(named(list))?;
            let asks: Vec<shown::Ask> =
                serde_json::from_slice(&asks).map_err(|e| format!("{list}: {e}"))?;
            let shown = shown::shown(&data(folder)?, &asks, what == "figure");
            let shown = shown.map_err(named(folder))?;
            println!(
                "{}",
                serde_json::to_string(&shown).map_err(|e| e.to_string())?
            );
            Ok(true)
        }
        ["played", log] if no_lists && over.is_none() => {
            let log = fs::read(log).map_err(named(log))?;
            let played = played::played(&played::text(&log));
            println!(
                "{}",
                serde_json::to_string(&played).map_err(|e| e.to_string())?
            );
            Ok(true)
        }
        _ => Err(HELP.into()),
    }
}

fn check(data: &Data, skins: &[String]) -> Result<bool, String> {
    let place = data.folder.display().to_string();
    let files = Files::read(data).map_err(named(&place))?;
    let project = check::bodyslide(data).map_err(named(&place))?;
    let report = check::check(&files, &project, skins).map_err(named(&place))?;
    report.bodies.iter().for_each(|line| println!("{line}"));
    say("Does not fit", &report.wrong);
    say(DAMAGED, &report.damaged);
    say(BUILD, &report.build);
    say(GUESS, &report.look);
    say("Could not be checked", &report.open);
    let wrong = [&report.wrong, &report.damaged, &report.build];
    let is_fine = wrong.into_iter().all(Vec::is_empty);
    if is_fine {
        println!("\nNothing is certainly wrong.");
    }
    Ok(is_fine)
}

enum For<'a> {
    Folder(&'a str),
    /// The same, but it says it as JSON.
    Page(&'a str),
    /// Writes nothing, and only says what this one gets, maybe as JSON.
    Npc(&'a str, bool),
}

/// Without `rules` it is about everybody.
fn write(
    data: &Data,
    plugins: &str,
    rules: Option<&str>,
    lists_of: Lists,
    wanted: &For,
) -> Result<bool, String> {
    let place = data.folder.display().to_string();
    let read = |file| {
        let json = fs::read(file).map_err(named(file))?;
        rules::read(&json).map_err(|e| format!("{file}: {e}"))
    };
    let mut rules = rules.map(read).transpose()?.unwrap_or_else(|| Rules {
        everybody: true,
        ..Rules::default()
    });
    let sources = format!("{place} with {plugins}");
    let game = Game::read_everything(data, Path::new(plugins)).map_err(named(&sources))?;
    let all_files = Files::read(data).map_err(named(&place))?;
    let mut others = Others::read(&all_files, &game).map_err(|e| e.to_string())?;
    let project = check::bodyslide(data).map_err(named(&place))?;
    let mut report = check::check(&all_files, &project, &[]).map_err(named(&place))?;
    let mut all = presets::of_obody(&project);
    let paints = paints::find(&all_files).map_err(named(&place))?;

    let has = |file: &str| all_files.has(&format!("SKSE\\Plugins\\{file}"));
    let packs = skins::read(&all_files, &report.packs, lists_of.skins).map_err(named(&place))?;
    let skins: Vec<_> = packs.iter().map(|skin| skin.name.clone()).collect();
    let is_foreign = |bodies: &[&'static Body]| write::is_foreign(bodies, &report.families);
    // One for another body was not meant if one for the other sex has this name and fits.
    let fit = all.iter().filter(|p| !is_foreign(&bodies_of_preset(p)));
    let fit: HashSet<_> = fit
        .map(|p| (p.name.clone(), presets::sex(p) as usize))
        .collect();
    all.retain(|preset| {
        let has = |sex| fit.contains(&(preset.name.clone(), sex));
        let sex = presets::sex(preset) as usize;
        has(sex) || !has(1 - sex)
    });
    presets::one_each(&mut all, |p| is_foreign(&bodies_of_preset(p)));
    let special = Special::read(&game);
    let bodies = catalog::Bodies::read(&all_files, &project).map_err(named(&place))?;
    let about = catalog::shapes(data, &bodies, &all, &special);
    let mut looks: [Vec<Item>; 3] = Default::default();
    looks[0].extend(all.iter().zip(about).map(|(preset, about)| Item {
        by_chance: others.by_chance(&preset.name) && !is_foreign(&bodies_of_preset(preset)),
        name: preset.name.clone(),
        about,
    }));
    let colours = colours::of_skins(&all_files, &packs);
    looks[1].extend(packs.iter().zip(colours).map(|(skin, colour)| {
        let is_by_chance = !lists(&others.skins.not_by_chance, &skin.name);
        let is_fine = rules::is_fine(&skin.name) && !is_foreign(&named_in(&skin.name));
        Item {
            by_chance: is_fine && is_by_chance,
            name: skin.name.clone(),
            about: catalog::skin(&all_files, skin, colour.as_deref(), &special),
        }
    }));
    let mods = catalog::mods_of(lists_of.mods).map_err(|e| e.to_string())?;
    let about = catalog::paints(&all_files, &paints, &special, &mods).map_err(named(&place))?;
    looks[2].extend(paints.iter().zip(about).map(|((name, parts), about)| Item {
        by_chance: !is_foreign(&paints::bodies_of(name, parts)),
        name: name.clone(),
        about,
    }));
    let types = &rules.types;
    let of_names = [&types.presets, &types.skins, &types.paints];
    for (items, of_names) in looks.iter_mut().zip(of_names) {
        for Item { name, about, .. } in items {
            let of_file = about.file.as_ref().and_then(|file| types.files.get(file));
            for own in of_file.into_iter().chain(of_names.get(name)) {
                about.correct(own, &special);
            }
        }
    }
    let known = looks[2].iter().map(|Item { name, about, .. }| {
        let about = (about.kind[0], about.sexes.clone());
        (name.clone(), about)
    });
    rules.paints = known.collect();
    let without = &rules.without;
    let without = [&without.presets, &without.skins, &without.paints];
    let mut is_off = false;
    for (at, off) in without.into_iter().enumerate() {
        for item in &mut looks[at] {
            let is_known = item.by_chance && item.about.out.is_none();
            item.by_chance = is_known && !lists(off, &item.name);
            is_off |= at < 2 && is_known && !item.by_chance;
        }
    }
    let for_all = |at: usize, sex: Option<Sex>| -> Vec<&Item> {
        let items = looks[at].iter().filter(|item| item.is_for_all());
        let items = items.filter(|item| sex.is_none_or(|sex| item.about.sexes.contains(&sex)));
        items.collect()
    };
    let own = [Sex::Female, Sex::Male].map(|sex| for_all(0, Some(sex)));
    let own_skins = for_all(1, None);
    let names = for_all(2, None);
    let of_game: Vec<Sex> = report.of_game.iter().map(|sex| (*sex).into()).collect();
    let changes = |sex| !of_game.contains(&sex);
    rules.tags = rules::tags_of(&game, &rules.people);
    let everybody = rules.everybody;
    if everybody {
        let sexes = [Sex::Female, Sex::Male];
        let has_shapes = sexes.map(|sex| changes(sex) && !others.is_off(sex));
        let has_skins = sexes.map(|sex| {
            let is_own = |skin: &&Skin| own_skins.iter().any(|own| own.name == skin.name);
            let mut of_sex = packs.iter().filter(is_own);
            // If there is only the skin that all have already, nobody needs it from us.
            let is_new = of_sex.any(|skin| skin.sexes().contains(&sex) && !skin.is_now(sex));
            !others.skins.off[sex as usize] && is_new
        });
        let all = general::rules(&looks, &rules, [has_shapes, has_skins]);
        rules.rules.extend(all);
    }
    for rule in others
        .skins
        .before
        .iter_mut()
        .chain(&mut others.skins.after)
    {
        rule.fill_in(&own_skins);
    }
    rules.own_bodies = clothes::own_bodies(&game, &all_files).map_err(named(&place))?;
    let who = rules.rules.iter_mut();
    let who = who.flat_map(|rule| [&mut rule.who].into_iter().chain(&mut rule.except));
    let who = who.chain(others.skins.who());
    rules::look_up(who, &game, data, &rules.tags).map_err(named(&place))?;
    for rule in &mut rules.rules {
        rule.fill_in_shapes(&own);
        rules::fill_in(&mut rule.skins, &own_skins);
        rules::fill_in(&mut rule.paints, &names);
    }

    write::can_read(&game)?;
    let shapes = shapes_of(data, &rules, &others, &all, &project).map_err(named(&place))?;
    // Our engine leaves the shapes to these. OBody NG takes the one that we choose for a person.
    let has_obody = has("OBody.dll");
    let has_menu = has_obody || has("autoBodyAE.dll");
    let shapes_by = match (has_obody, has_menu) {
        (true, _) => By::UsForPeople,
        (_, true) => By::Others,
        _ => By::Us,
    };
    let by = (shapes_by, !has("OSkin.dll"));
    let mut list = list::make(&game, &rules, &others, &shapes, &packs, &paints, by);
    // Our engine does nothing before 1.6.1170, and gives no paints from 1.7 on.
    let version = racemenu::game_version(data);
    let too_old = version.is_some_and(|version| version < [1, 6, 1170]);
    let engine = own_engine().filter(|_| !too_old);
    let has_engine = !too_old && (engine.is_some() || has("AtriumLooks.dll"));
    let no_paints = no_paints(version, has_engine);
    if no_paints.is_some() {
        // They stay in the text for the engine, which leaves them out by itself.
        list.looks.iter_mut().for_each(|look| look.paints.clear());
        list.counts.iter_mut().for_each(|count| count.paints = 0);
    }
    let chosen = list.looks.iter().filter_map(|look| {
        let sex = rules::sex(&game, look.npc)?;
        let one = match (&*look.shape.0, &look.shape.1) {
            ([one], _) => Some(&*shapes[sex as usize][*one].0),
            // The numbers are for less than 100 of 100, and the dice said no.
            ([], From::Rule(_)) => None,
            _ => return None,
        };
        Some((look.npc.id, one))
    });
    let chosen = has_obody.then(|| chosen.collect());
    let of_others = list.looks.iter().filter(|look| look.skin.1 == From::Others);
    let of_others = of_others.map(|look| look.npc.id).collect();
    let files = write::make(
        &game,
        &rules,
        &all,
        &packs,
        &others,
        chosen.as_ref(),
        &of_others,
    )?;
    let groups = choices::who_is_in(&game, data).map_err(named(&place))?;
    let known = why::Known {
        groups: &groups,
        game: &game,
        rules: &rules,
        shapes: &shapes,
        skins: &packs,
    };
    let (output, json) = match wanted {
        For::Folder(output) => (*output, false),
        For::Page(output) => (*output, true),
        For::Npc(npc, json) => {
            let all = known.why(&list, npc)?;
            if *json {
                let json = serde_json::to_string(&all).map_err(|e| e.to_string())?;
                println!("{json}");
            } else {
                let all: Vec<_> = all.iter().map(why::PersonGets::text).collect();
                print!("{}", all.join("\n"));
            }
            return Ok(true);
        }
    };
    write::save(&files, Path::new(output)).map_err(named(output))?;
    list::save(&list.text, Path::new(output)).map_err(named(output))?;
    // With an old runtime it would crash the game.
    let is_runtime_old = racemenu::is_runtime_old();
    if let Some(engine) = engine.as_ref().filter(|_| !is_runtime_old) {
        let to = Path::new(output).join(list::ENGINE.replace('\\', "/"));
        fs::copy(engine, to).map_err(named(output))?;
    }
    let counts = list.counts.iter().zip(&rules.rules);
    let mut summed: Vec<RuleCount> = Vec::new();
    for (count, rule) in counts {
        let paints = (count.paints * usize::from(rule.chance)).div_ceil(100);
        match summed.last_mut().filter(|last| last.name == rule.name) {
            Some(last) => {
                last.shapes += count.shapes;
                last.skins += count.skins;
                last.paints += paints;
            }
            None => summed.push(RuleCount {
                name: rule.name.clone(),
                shapes: count.shapes,
                skins: count.skins,
                paints,
            }),
        }
    }
    let mut plan = Plan {
        rules: summed,
        left_out: files.left_out,
        ..Plan::default()
    };
    let theirs = list.from_others;
    if theirs.shapes + theirs.skins > 0 {
        let from = "From the settings for OBody NG and OSkin NG";
        let (shapes, skins) = (theirs.shapes, theirs.skins);
        plan.note(format!(
            "{from}: a shape for {}, a skin for {}",
            persons(shapes),
            with_commas(skins)
        ));
    }
    let by_bodygen = |look: &&Look| look.shape.1 == From::BodyGen;
    let in_bodygen = list.looks.iter().filter(by_bodygen).count();
    if in_bodygen > 0 {
        let who = people(in_bodygen, "keeps", "keep");
        plan.note(format!("{who} the shape that another mod gives them"));
    }
    let is_old = |look: &&Look| look.shape.1 == From::Old;
    let old = list.looks.iter().filter(is_old).count();
    if old > 0 {
        let who = people(old, "is old and keeps", "are old and keep");
        plan.note(format!(
            "{who} their shape, unless you choose something else"
        ));
    }
    // For all others nothing is chosen, so there is nothing to say.
    let is_meant = |look: &&Look| {
        let mut all = rules.rules.iter();
        rules.heights > 0 || all.any(|rule| rule.is_for(&game, look.npc))
    };
    let kept = list.looks.iter().filter(is_meant);
    let kept: Vec<_> = kept.filter_map(|l| rules.kept(&game, l.npc)).collect();
    let own = "a body of their own from a mod. It stays unless you choose for them alone";
    for (what, [one, more], why) in [
        (
            Kept::Never,
            ["never changes,", "never change,"],
            "as you chose",
        ),
        (
            Kept::Ube,
            ["has", "have"],
            "the body UBE. Nothing here is made for it, so they stay as they are",
        ),
        (
            Kept::Follower,
            ["stays", "stay"],
            "as they are, since they can follow you and Followers is off",
        ),
        (Kept::Body, ["has", "have"], own),
        (
            Kept::Being,
            ["is", "are"],
            "not like others, such as ghosts and Dremora. They stay as they are unless you choose for them",
        ),
    ] {
        let count = kept.iter().filter(|kept| **kept == what).count();
        if count > 0 {
            plan.note(format!("{} {why}", people(count, one, more)));
        }
    }
    match &rules.player {
        Some(_) if has_menu => {
            let why = "Choose the shape of your character in the menu of OBody NG or AutoBody AE";
            plan.note(why.into());
        }
        Some(preset) => {
            let is_for = |sex| {
                let mut all = all.iter();
                all.any(|one| one.name == *preset && presets::sex(one) == sex)
            };
            let only = match [Sex::Female, Sex::Male].map(is_for) {
                [true, false] => Some(", if you play a woman"),
                [false, true] => Some(", if you play a man"),
                [true, true] => Some(""),
                // It is missing, and that is said elsewhere.
                [false, false] => None,
            };
            plan.notes.extend(
                only.map(|only| format!("Your character gets the shape \"{preset}\"{only}")),
            );
        }
        None => (),
    }
    let shaped = list.looks.iter().filter(|look| !look.shape.0.is_empty());
    let shaped: Vec<_> = shaped.map(|look| look.npc).collect();
    for (sex, people) in [(Sex::Female, "Women"), (Sex::Male, "Men")] {
        let of_player = |one: &&&Preset| rules.player.as_ref() == Some(&one.name);
        let mut of_player = all.iter().filter(of_player);
        let gets_shapes = of_player.any(|preset| presets::sex(preset) == sex)
            || shaped.iter().any(|npc| rules::sex(&game, npc) == Some(sex));
        if gets_shapes && bodies.has_shape(data, sex, &all) {
            let why =
                "the body has a shape in it already, and every other shape comes on top of it";
            report.build.push(format!("{people}: {why}"));
        }
    }
    let clothes = clothes::check(&game, &all_files, &shaped).map_err(named(&place))?;
    if clothes.old > 0 {
        let why = "NPC clothing does not know your newest mods yet. It does after Deploy";
        plan.note(why.into());
    }
    let [shares, of_skins] = rules.shares.are_set();
    let shares = has_menu && (shares || rules.work);
    if everybody && shares && has_obody {
        plan.note(
            "OBody NG chooses for each guard, bandit and others like them. Their work and your numbers do not count there"
                .into(),
        );
    }
    let has_shapes = everybody || rules.rules.iter().any(|rule| !rule.presets.is_empty());
    if shapes_by == By::Others && has_shapes {
        plan.note(
            "AutoBody AE is on and chooses each shape, so your choices for shapes do not count. Without it they do"
                .into(),
        );
    }
    if everybody && has("OSkin.dll") && of_skins {
        plan.note(
            "OSkin NG is on and chooses each skin, so the numbers for skins do not count. Without it they do"
                .into(),
        );
    }
    let [shape, skin] = files.by_chance;
    for (other, what, is_by_chance) in [
        ("OBody NG", "shape", has_obody && shape),
        ("OSkin NG", "skin", has("OSkin.dll") && skin),
    ] {
        if is_by_chance && !rules.rules.is_empty() {
            plan.note(format!(
                "{other} is on and gives a {what} by chance to everybody for whom nothing is chosen here"
            ));
        }
    }
    if !files.not_found.is_empty() {
        let names = why::some(&files.not_found);
        plan.note(format!(
            "OBody NG has settings for these names, but your choices here may come first: {names}"
        ));
    }
    let mut own = list.counts.iter().zip(&rules.rules);
    let given = own.any(|(count, rule)| count.skins > 0 && rule.source == Source::User);
    if !others.skins.of_user.is_empty() && given {
        let names = others.skins.of_user.join(", ");
        plan.note(format!(
            "These rules in the settings file of OSkin NG only count after yours: {names}"
        ));
    }
    if !others.skins.open.is_empty() && !has("OSkin.dll") {
        let names = others.skins.open.join(", ");
        plan.note(format!(
            "Atrium looks cannot follow these rules for OSkin NG: {names}"
        ));
    }
    let mut unknown = write::unknown(&rules, &all, &skins);
    unknown.extend(list::unknown_paints(&rules, &paints));
    let nobody = |count: &list::Count| count.shapes + count.skins == 0;
    if everybody && list.counts.iter().chain([&theirs]).all(nobody) {
        if is_off {
            let why = "You turned off all shapes and skins that fit";
            plan.problem("Nobody gets a look", vec![why.into()]);
        } else {
            unknown.push("A shape or a skin that fits the body".into());
        }
    }
    for (sex, people) in [(Sex::Female, "women"), (Sex::Male, "men")] {
        if !changes(sex) && !shapes[sex as usize].is_empty() {
            let why = "The one of the game cannot change its shape";
            unknown.push(format!("A body from a mod for {people}. {why}"));
        }
    }
    // The parts of the body that somebody gets a paint on.
    let given = list.counts.iter().zip(&rules.rules);
    let given = given.filter(|(count, _)| count.paints > 0);
    let given: Vec<_> = given.flat_map(|(_, rule)| &rule.paints).cloned().collect();
    let given = paints.iter().filter(|(name, _)| rules::lists(&given, name));
    let areas: BTreeSet<_> = given.flat_map(|(_, parts)| parts).map(|p| p.0).collect();
    let engine = has_engine;
    let used = |list: fn(&Rule) -> &Vec<String>| rules.rules.iter().any(|r| !list(r).is_empty());
    let (shapes, skins) = (used(|r| &r.presets), used(|r| &r.skins));
    let painted = used(|r| &r.paints);
    let shapers = [
        ("OBody NG Weight", "OBodyNGWeight.dll"),
        ("Body Change NG", "BodyChangeNG.dll"),
        ("Dynamic Physique", "DynamicPhysique.dll"),
    ];
    let shapers = shapers.into_iter().filter(|(_, dll)| has(dll));
    let shapers: Vec<_> = shapers.map(|(name, _)| name).collect();
    if shapes && !shapers.is_empty() {
        let why = "can change the shape of the same people too, and both add up. Keep only one";
        plan.note(format!("{} {why}", shapers.join(" and ")));
    }
    let used: BTreeSet<_> = list.looks.iter().flat_map(|look| &look.skin.0).collect();
    let files = used.iter().flat_map(|at| packs[**at].files(&all_files));
    if let Some(why) = large(used.len(), skins::size(&files.collect())) {
        plan.note(why);
    }
    if let Some(why) = no_paints.filter(|_| painted) {
        plan.note(why.into());
    }
    let [for_shapes, for_skins, for_heights, for_player] = if too_old {
        [
            "OBody NG, for shapes",
            "OSkin NG, for skins",
            "A newer Skyrim, for heights",
            "A newer Skyrim, for the shape of your character",
        ]
    } else {
        [
            "Atrium looks or OBody NG, for shapes",
            "Atrium looks or OSkin NG, for skins",
            "Atrium looks, for heights",
            "Atrium looks, for the shape of your character",
        ]
    };
    // SKSE looks for this file before it loads our engine. Without the version nobody knows its name.
    let library = version.map(|[a, b, c]| format!("versionlib-{a}-{b}-{c}-0.bin"));
    for (missing, who) in [
        (
            engine && !has("skee64.dll"),
            "RaceMenu, which Atrium looks needs",
        ),
        (
            engine && library.is_some_and(|file| !has(&file)),
            "Address Library for this version of Skyrim, which Atrium looks needs",
        ),
        (
            engine && is_runtime_old,
            "The newest Visual C++ Redistributable (x64) from Microsoft, which Atrium looks needs",
        ),
        (shapes && !engine && !has("OBody.dll"), for_shapes),
        (skins && !engine && !has("OSkin.dll"), for_skins),
        // A few come with one press, so without them the rest must still work.
        (painted && !engine && !too_old, "Atrium looks, for tattoos"),
        (rules.heights > 0 && !engine, for_heights),
        (rules.player.is_some() && !engine && !has_menu, for_player),
    ] {
        if missing {
            plan.needs.push(who);
        }
    }
    if let Some([a, b, c]) = version.filter(|_| too_old && !plan.needs.is_empty()) {
        plan.note(format!(
            "Atrium looks needs Skyrim 1.6.1170 or newer, and this is {a}.{b}.{c}"
        ));
    }
    unknown.extend(plan.needs.iter().map(|need| String::from(*need)));
    let settings = Settings::read(&all_files).map_err(named(&place))?;
    let has_shapes = !shaped.is_empty() || rules.player.is_some();
    let mut off = settings.against_paints(&Vec::from_iter(areas));
    off.extend(settings.against_shapes().filter(|_| has_shapes));
    let wrong = [&unknown, &report.wrong, &report.damaged, &report.build];
    let is_fine = wrong.into_iter().all(Vec::is_empty) && off.is_empty();
    for Off { title, setting } in off {
        let name = setting.split(':').next().unwrap_or_default();
        let lines = vec![format!("{name} is 0 in the settings of RaceMenu")];
        plan.problem(title, lines);
        plan.opens("settings", Some(setting));
    }
    plan.problem("Not there, so nobody gets it", unknown);
    let is_skeleton = |line: &String| line == check::NO_SKELETON;
    let (skeleton, wrong): (Vec<_>, Vec<_>) = report.wrong.into_iter().partition(is_skeleton);
    if !skeleton.is_empty() {
        let why = "The body mod needs it to move in the right way";
        plan.problem("XP32 Maximum Skeleton is missing", vec![why.into()]);
    }
    plan.problem("Does not fit", wrong);
    if !report.damaged.is_empty() {
        let why = "Nothing in them counts. Repair them, or install their mods again";
        let line = format!("{}. {why}", report.damaged.join(", "));
        plan.problem(DAMAGED, vec![line]);
    }
    if !report.build.is_empty() {
        plan.problem(BUILD, report.build);
        plan.opens("outfits", None);
    }
    let pieces = clothes.stiff.iter().take(SHOWN);
    let mut pieces: Vec<_> = pieces.map(|(name, n)| format!("{name}: {n}")).collect();
    if clothes.stiff.len() > SHOWN {
        pieces.push(format!("and {} more", clothes.stiff.len() - SHOWN));
    }
    let whose = if clothes.people == shaped.len() {
        persons(clothes.people)
    } else {
        let [some, all] = [clothes.people, shaped.len()].map(with_commas);
        format!("{some} of {all} people")
    };
    let title = format!(
        "The clothes of {whose} may not fit their new shape yet. Build them in Outfit builder"
    );
    if !pieces.is_empty() {
        plan.problem(&title, pieces);
        plan.opens("outfits", None);
        plan.is_hint();
    }
    let mut guess = write::foreign(&rules, &all, &paints, &report.families);
    guess.extend(general::for_others(&game, &rules, &looks));
    if !guess.is_empty() {
        plan.problem(GUESS, guess);
        plan.is_hint();
    }
    if json {
        plan.npcs = list.looks.iter().map(|look| known.person(look)).collect();
        let files = list.copies.into_iter();
        plan.files = files.map(|(to, from)| Needed { to, from }).collect();
        println!(
            "{}",
            serde_json::to_string(&plan).map_err(|e| e.to_string())?
        );
    } else {
        plan.print();
    }
    Ok(is_fine)
}

/// A graphics card with little memory gets slow if many people near have different large skins.
fn large(skins: usize, bytes: u64) -> Option<String> {
    let much = 2_000_000_000;
    (skins > 1 && bytes >= much).then(|| {
        format!(
            "The {skins} skins that people get are {:.1} GB large. The graphics card needs those of \
             everybody near you at once. If the game gets slow in towns, turn off some of the largest under Your mods",
            bytes as f64 / 1e9
        )
    })
}

/// Of a rule, how many NPCs get a shape, a skin and about how many a paint.
#[derive(Serialize)]
struct RuleCount {
    name: String,
    shapes: usize,
    skins: usize,
    paints: usize,
}

#[derive(Serialize)]
struct Problem {
    title: String,
    lines: Vec<String>,
    /// The tool that can repair it.
    #[serde(skip_serializing_if = "Option::is_none")]
    open: Option<Open>,
    /// The looks work without it too.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    is_hint: bool,
}

#[derive(Serialize)]
struct Open {
    kind: &'static str,
    /// The place in it.
    #[serde(skip_serializing_if = "Option::is_none")]
    at: Option<String>,
}

/// What `write` says.
#[derive(Default, Serialize)]
struct Plan {
    rules: Vec<RuleCount>,
    /// Children, or not surely adults.
    left_out: usize,
    notes: Vec<String>,
    /// Mods without which the rules do nothing. They are in the problems too.
    needs: Vec<&'static str>,
    problems: Vec<Problem>,
    /// All adults. Only for a page.
    npcs: Vec<why::PersonGets>,
    /// What the output still needs, for whoever makes a mod of it. The files of a skin are large.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    files: Vec<Needed>,
}

#[derive(Serialize)]
struct Needed {
    to: String,
    from: PathBuf,
}

impl Plan {
    fn note(&mut self, note: String) {
        self.notes.push(note);
    }

    fn problem(&mut self, title: &str, lines: Vec<String>) {
        if !lines.is_empty() {
            let title = title.into();
            self.problems.push(Problem {
                title,
                lines,
                open: None,
                is_hint: false,
            });
        }
    }

    /// The last problem is only good to know.
    fn is_hint(&mut self) {
        if let Some(problem) = self.problems.last_mut() {
            problem.is_hint = true;
        }
    }

    /// For the last problem.
    fn opens(&mut self, kind: &'static str, at: Option<String>) {
        if let Some(problem) = self.problems.last_mut() {
            problem.open = Some(Open { kind, at });
        }
    }

    fn print(&self) {
        for rule in &self.rules {
            let (name, shapes, skins) = (&rule.name, rule.shapes, rule.skins);
            let paints = rule.paints;
            println!(
                "{name}: a shape for {}, a skin for {skins}, a tattoo for {paints}",
                persons(shapes)
            );
        }
        self.notes.iter().for_each(|note| println!("{note}"));
        let left_out = self.left_out;
        println!("Children, or not surely adults: {left_out} people left out");
        for Problem { title, lines, .. } in &self.problems {
            say(title, lines);
        }
    }
}

/// "1 person keeps" or "2 people keep"
fn people(count: usize, one: &str, more: &str) -> String {
    let what = if count == 1 { one } else { more };
    format!("{} {what}", persons(count))
}

fn persons(count: usize) -> String {
    match count {
        1 => "1 person".into(),
        _ => format!("{} people", with_commas(count)),
    }
}

/// "8,040", as the window writes all numbers.
fn with_commas(count: usize) -> String {
    match count {
        0..1000 => count.to_string(),
        _ => format!("{},{:03}", with_commas(count / 1000), count % 1000),
    }
}

/// Why nobody gets a paint in this game. Our engine does not run before 1.6.1170, and leaves them out
/// from 1.7 on.
fn no_paints(version: Option<[u32; 3]>, engine: bool) -> Option<&'static str> {
    let version = version?;
    let why = "Skyrim 1.7 gets no tattoos yet, since RaceMenu can crash the game there";
    match version < [1, 6, 1170] {
        true => Some("Tattoos need Skyrim 1.6.1170 or newer"),
        false => (engine && version >= [1, 7, 0]).then_some(why),
    }
}

/// The engine that came with this program. It goes into the output, so nobody has to install it.
fn own_engine() -> Option<PathBuf> {
    let name = list::ENGINE.rsplit('\\').next()?;
    let file = env::current_exe().ok()?.with_file_name(name);
    file.is_file().then_some(file)
}

/// Reads the presets that a rule or the settings for OBody NG name.
fn shapes_of(
    data: &Data,
    rules: &Rules,
    others: &Others,
    all: &[&Preset],
    project: &Project,
) -> io::Result<list::Shapes> {
    let mut shapes = list::Shapes::default();
    for sex in [Sex::Female, Sex::Male] {
        let body = shapes::Body::read(project, sex)?;
        for preset in all.iter().filter(|preset| presets::sex(preset) == sex) {
            let name = &preset.name;
            if others.uses(name) || rules.naming(name, sex).next().is_some() {
                let sliders = body.sliders(data, preset)?;
                shapes[sex as usize].push((preset.name.clone(), sliders));
            }
        }
    }
    Ok(shapes)
}

/// Of the clothing without morphs.
const SHOWN: usize = 10;
const BUILD: &str = "The body must be built again, in Outfit builder";
const DAMAGED: &str = "Damaged settings of other mods";
const GUESS: &str = "Look at this in the game, it is a guess";

fn named(place: &str) -> impl Fn(io::Error) -> String {
    move |e| format!("{place}: {e}")
}

fn say(title: &str, lines: &[String]) {
    if !lines.is_empty() {
        println!("\n{title}:");
        lines.iter().for_each(|line| println!("  {line}"));
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn long_numbers_have_commas() {
        let all = [0, 999, 1000, 8040, 1_020_003].map(super::with_commas);
        assert_eq!(all, ["0", "999", "1,000", "8,040", "1,020,003"]);
    }

    #[test]
    fn only_many_large_skins_are_worth_a_note() {
        assert_eq!(super::large(30, 1_999_999_999), None);
        assert_eq!(super::large(1, 5_000_000_000), None);
        let note = super::large(30, 2_540_000_000).unwrap();
        assert!(note.starts_with("The 30 skins that people get are 2.5 GB large."));
    }
}
