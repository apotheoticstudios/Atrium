//! The settings files of SKSE plugins, INI and TOML. No menu describes them, so the value that is
//! there now says what kind of setting it is, and the comments beside it are the help.
use crate::chords::Form;
use crate::menus::{Look, Menus, Mod, Page, Place, Setting, at, is_wanted, replace, save};
use crate::value::Kind;
use crate::{chords, comments, entries, ini, letters, presets};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::{fs, io};

/// Names of files that are not in the folder for plugins start with this.
const LOOKS: &str = "Interface/";
const STARTS: [&str; 3] = ["defaults", "default", "factory"];

/// A setting, and what stands for it in the file.
struct Line<'a> {
    section: &'a str,
    key: &'a str,
    setting: Setting,
    /// The value as it is written.
    raw: &'a str,
    /// The comment behind it, with the space before.
    rest: &'a str,
}

/// Adds the files that lie directly in the folder, and those that [`of_plugin`] and [`looks`] find.
/// All others in folders below are rules and data. `first` has them as their mods brought them.
pub fn read(
    data: &Path,
    first: Option<&Path>,
    only: Option<&[&str]>,
    menus: &mut Menus,
) -> io::Result<()> {
    let files = files(data, data)?;
    let first = first.map(|first| self::files(first, data)).transpose()?;
    let first = first.unwrap_or_default();
    let customs: Vec<_> = files
        .iter()
        .filter_map(|file| custom(&files, file))
        .collect();
    let shared = presets::folders(&path(data, ""));
    for file in files.iter().filter(|file| !customs.contains(file)) {
        let name = self::name(file);
        if !is_wanted(&name, only) {
            continue;
        }
        let toml = is_toml(file);
        let brought = named(&first, &name).map(|file| both(&first, file).collect());
        let mut brought: Vec<_> = brought.and_then(Result::ok).unwrap_or_default();
        let is_fine = brought.first().is_some_and(|text| !text.trim().is_empty());
        let problem = match text(file) {
            Ok(text) if text.trim().is_empty() => Some(at(file, EMPTY)),
            text => text.err(),
        };
        if let Some(problem) = problem.filter(|_| is_fine) {
            menus.mods.push(Mod {
                title: title(&name),
                name,
                damaged: Some(problem),
                ..Mod::default()
            });
            continue;
        }
        let (mut here, mut whole) = (Vec::new(), true);
        for text in both(&files, file) {
            match text {
                Ok(text) => here.push(text),
                Err(problem) => {
                    menus.problems.push(problem);
                    whole = false;
                }
            }
        }
        let is_update = !brought.is_empty();
        if !is_update {
            brought.extend(starts_with(file));
        }
        let windows = [&here, &brought].into_iter().find_map(|of| about_keys(of));
        let mut settings = merged(&here, toml);
        let mut brought = merged(&brought, toml);
        let is_same = |old: &Setting, new: &Setting| old.id.eq_ignore_ascii_case(&new.id);
        for new in &mut brought {
            // Some plugins write their file again without a word about it.
            match settings.iter_mut().find(|old| is_same(old, new)) {
                Some(old) if old.help.is_empty() => old.help.clone_from(&new.help),
                Some(old) => new.help.clone_from(&old.help),
                None => (),
            }
            if let Some(old) = settings.iter_mut().find(|old| is_same(old, new))
                && old.look.about.is_empty()
            {
                old.look.about.clone_from(&new.look.about);
            }
        }
        for one in settings.iter_mut().chain(&mut brought) {
            comments::explain(one, windows);
        }
        // Beside keys with names, as in `Lamp = RCtrl+N`, an empty text is no key, and others can be
        // held with a single one.
        let named =
            |one: &&Setting| matches!(one.kind, Kind::Key { form, .. } if form == Form::Names);
        let all = settings.iter().chain(&brought).filter(named);
        let groups: HashSet<_> = all.map(|one| one.group.clone()).collect();
        for one in settings.iter_mut().chain(&mut brought) {
            if !groups.contains(&one.group) {
                continue;
            }
            let is_name = one.value.is_string() || one.id.starts_with('s');
            let keys = match comments::by_name(one, Form::Names) {
                _ if !is_name || !comments::can_be_key(&one.id) => None,
                None if one.value == "" => Some(0.into()),
                keys => keys,
            };
            if let Some(keys) = keys {
                (one.kind, one.value, one.why) = (Kind::key(false, Form::Names), keys, None);
            } else if matches!(one.kind, Kind::Key { form, .. } if form == Form::Name) {
                one.kind = Kind::key(false, Form::Names);
            }
        }
        for mut new in brought {
            if let Some(old) = settings.iter_mut().find(|old| is_same(old, &new)) {
                comments::is_still_a_key(old, &new);
                old.default = new.value;
            } else if is_update && whole && is_missing(&here, &new, toml) {
                let beside = |old: &Setting| old.group.eq_ignore_ascii_case(&new.group);
                let last = settings.iter().rposition(beside);
                (new.default, new.missing) = (new.value.clone(), true);
                settings.insert(last.map_or(settings.len(), |last| last + 1), new);
            }
        }
        note_held(&mut settings);
        name_by_section(&mut settings);
        for at in (1..settings.len()).rev() {
            if settings[at].group == settings[at - 1].group {
                settings[at].look.about.clear();
            }
        }
        if let Some((folder, _)) = name.split_once('/') {
            let all = profiles(&path(data, folder))?;
            for one in &mut settings {
                // The profile is a choice of those that are there.
                if all.len() > 1 && all.iter().any(|file| is_named(one, file)) {
                    let names = all.iter().filter_map(|file| file.file_name());
                    let names = names.map(|name| name.to_string_lossy().into_owned());
                    one.look.words = names.collect();
                }
            }
        }
        if !settings.is_empty() {
            let pages = vec![Page {
                title: String::new(),
                settings,
            }];
            let presets = presets::read(file, &shared, &pages, |file| {
                merged(&[text(file).unwrap_or_default()], toml)
            });
            menus.mods.push(Mod {
                title: title(&name),
                name,
                pages,
                presets,
                ..Mod::default()
            });
        }
    }
    Ok(())
}

/// What a mod starts with can be in a second file, as in `Lamp.defaults.ini` beside `Lamp.ini`.
pub fn starts_with(file: &Path) -> Option<String> {
    let [name, end] = [file.file_stem(), file.extension()].map(Option::unwrap_or_default);
    let (name, end) = (name.to_string_lossy(), end.to_string_lossy());
    let mut all = STARTS.iter();
    all.find_map(|what| text(&file.with_file_name(format!("{name}.{what}.{end}"))).ok())
}

/// A file with what a mod starts with shows only what the one beside it does not have.
pub fn without_starts(mods: &mut Vec<Mod>) {
    let mut all: HashMap<String, HashSet<String>> = HashMap::new();
    for one in mods.iter() {
        let own = || format!("SKSE/Plugins/{}", one.name);
        let file = one.file.clone().unwrap_or_else(own).to_lowercase();
        let settings = one.pages.iter().flat_map(|page| &page.settings);
        let ids = settings.map(|setting| setting.id.to_lowercase());
        all.entry(file).or_default().extend(ids);
    }
    mods.retain_mut(|one| {
        let (start, end) = one.name.rsplit_once('.').unwrap_or_default();
        let (start, what) = start.rsplit_once('.').unwrap_or_default();
        if !STARTS.iter().any(|one| one.eq_ignore_ascii_case(what)) {
            return true;
        }
        let whole = format!("{start}.{end}");
        let has = all.get(&format!("SKSE/Plugins/{whole}").to_lowercase());
        let Some(has) = has.filter(|has| !has.is_empty()) else {
            return true;
        };
        one.title = title(&whole);
        for page in &mut one.pages {
            let settings = &mut page.settings;
            settings.retain(|setting| !has.contains(&setting.id.to_lowercase()));
        }
        one.pages.iter().any(|page| !page.settings.is_empty())
    });
}

/// A plugin reads what its menu in the game saved after its own file, as Wayfarer and Inventory
/// Renamer say. So what both have is only in the menu, unless the file has another value and nobody
/// changed the menu: then the file still counts. The rest of the file is called `Lamp: more`.
pub fn without_menus(mods: &mut Vec<Mod>) {
    fn all(one: &Mod, place: Place) -> impl Iterator<Item = &Setting> {
        let all = one.pages.iter().flat_map(|page| &page.settings);
        all.filter(move |setting| setting.place == place)
    }
    let section = |id: &str| id.split_once(':').unwrap_or_default().1.to_lowercase();
    let number = |value: &Value| match value {
        Value::Bool(on) => Some(f64::from(u8::from(*on))),
        value => value.as_f64(),
    };
    let is_same = |a: &Value, b: &Value| match (number(a), number(b)) {
        (Some(a), Some(b)) => (a - b).abs() < 1e-5,
        _ => a == b,
    };
    let (mut hidden, mut titles) = (HashSet::new(), HashMap::new());
    for file in mods.iter().filter(|one| one.file.is_none()) {
        let name = file.name.rsplit_once('.').unwrap_or_default().0;
        let menu = mods.iter().find(|one| {
            one.name.eq_ignore_ascii_case(name) && all(one, Place::File).next().is_some()
        });
        let Some(menu) = menu else { continue };
        titles.insert(file.name.clone(), format!("{}: more", menu.title));
        for setting in all(file, Place::Plugin) {
            let bare = comments::bare_name(&setting.id);
            let is_named = |one: &&Setting| comments::bare_name(&one.id) == bare;
            let in_menu: Vec<_> = all(menu, Place::File).filter(is_named).collect();
            let is_beside = |one: &&&Setting| section(&one.id) == section(&setting.id);
            // `UiScale` is in another section there, but `Enabled` alone can be anything.
            let is_only = in_menu.len() == 1
                && bare.contains(' ')
                && all(file, Place::Plugin).filter(is_named).count() == 1;
            let here = in_menu.iter().find(is_beside);
            let here = here.or_else(|| in_menu.first().filter(|_| is_only));
            let wins = here.is_some_and(|one| {
                is_same(&one.value, &setting.value)
                    || !one.default.is_null() && !is_same(&one.value, &one.default)
            });
            if wins {
                hidden.insert((file.name.clone(), setting.id.clone()));
            }
        }
    }
    mods.retain_mut(|one| {
        let Some(title) = titles.remove(&one.name) else {
            return true;
        };
        one.title = title;
        for page in &mut one.pages {
            let is_hidden = |id: &String| hidden.contains(&(one.name.clone(), id.clone()));
            page.settings.retain(|setting| !is_hidden(&setting.id));
        }
        // A damaged one has none.
        one.damaged.is_some() || one.pages.iter().any(|page| !page.settings.is_empty())
    });
}

/// Puts the file of the mod in the place of a damaged one, which stays beside it. Without one, the
/// plugin starts with what its mod brought in another file.
pub fn repair(data: &Path, first: Option<&Path>, name: &str) -> Result<(), String> {
    let file = path(data, name);
    let brought = first.map(|first| fs::read(path(first, name)));
    let brought = match brought.transpose() {
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        brought => brought.map_err(|e| at(&file, e))?,
    };
    let end = |end: &str| {
        let mut name = file.file_name().unwrap_or_default().to_owned();
        name.push(end);
        file.with_file_name(name)
    };
    let (new, old) = (end(".atrium-new"), end(".damaged"));
    let done = match &brought {
        Some(brought) => fs::write(&new, brought)
            .and_then(|()| fs::copy(&file, &old))
            .and_then(|_| replace(&new, &file)),
        None => replace(&file, &old),
    };
    done.map_err(|e| {
        let _ = fs::remove_file(&new);
        at(&file, e)
    })
}

fn named<'a>(files: &'a [PathBuf], name: &str) -> Option<&'a PathBuf> {
    let has = |file: &&PathBuf| self::name(file).eq_ignore_ascii_case(name);
    files.iter().find(has)
}

/// The path below the folder for plugins, such as `Lamp/Settings.ini` or `Lamp/Profiles/Oil.ini`, or
/// the one in Data that starts with `Interface/`.
fn name(file: &Path) -> String {
    let mut parts = file.iter().rev().map(|part| part.to_string_lossy());
    let mut next = || parts.next().unwrap_or_default();
    let (file, folder, above) = (next(), next(), next());
    if folder.eq_ignore_ascii_case("Plugins") {
        file.into()
    } else if above.eq_ignore_ascii_case("Interface") {
        format!("{LOOKS}{folder}/{file}")
    } else if folder.eq_ignore_ascii_case("Profiles") && !above.eq_ignore_ascii_case("Plugins") {
        format!("{above}/{folder}/{file}")
    } else {
        format!("{folder}/{file}")
    }
}

/// Where the file with this name is.
pub fn path(data: &Path, name: &str) -> PathBuf {
    if name.starts_with(LOOKS) {
        data.join(name)
    } else {
        data.join("SKSE").join("Plugins").join(name)
    }
}

/// `Lamp/Settings.ini` as "Lamp: Settings", `Lamp/Profiles/Oil.ini` as "Lamp: Profile Oil", and
/// `Lamp/Lamp.ini` as "Lamp".
pub fn title(name: &str) -> String {
    let name = name.strip_prefix(LOOKS).unwrap_or(name);
    let name = name.rsplit_once('.').map_or(name, |(name, _)| name);
    match name.split_once('/') {
        Some((folder, file)) if folder.eq_ignore_ascii_case(file) => folder.into(),
        Some((folder, file)) => {
            if let Some((_, profile)) = file.split_once('/') {
                return format!("{folder}: Profile {profile}");
            }
            let (first, rest) = file.split_at(file.chars().next().map_or(0, char::len_utf8));
            format!("{folder}: {}{rest}", first.to_uppercase())
        }
        None => name.into(),
    }
}

/// The files with these endings that belong to a plugin by their names: beside `Lamp.dll`, those are
/// `Lamp.json`, `Lamp/Lamp.json` and `Lamp/Settings.json`, and [`profile`]. Others can be anything.
/// `is_of_plugin` in `crates/storage/src/mod_settings.rs` is the same rule. The plugins are those in `of`, because
/// `folder` can have nothing but settings.
pub fn of_plugin(folder: &Path, of: &Path, ends: &[&str]) -> io::Result<Vec<PathBuf>> {
    const WORDS: [&str; 6] = [
        "setting",
        "config",
        "option",
        "control",
        "style",
        "preference",
    ];
    let plugins = plugins(of)?;
    let mut files = Vec::new();
    for path in entries(&folder.join("SKSE").join("Plugins"))? {
        if path.is_file() {
            files.extend(plugins.contains(&stem(&path)).then_some(path));
        } else if let Some(folder) = path
            .file_name()
            .map(|name| name.to_string_lossy().to_lowercase())
            && plugins.contains(&folder)
        {
            let is_own = |file: &PathBuf| {
                let name = stem(file);
                file.is_file() && (name == folder || WORDS.iter().any(|word| name.contains(word)))
            };
            files.extend(entries(&path)?.into_iter().filter(is_own));
            files.extend(profile(&path, of)?);
        }
    }
    files.retain(|file| ends.iter().any(|end| has_end(file, end)));
    Ok(files)
}

/// The files in the folder `Profiles` of a plugin.
fn profiles(own: &Path) -> io::Result<Vec<PathBuf>> {
    let is_it = |path: &PathBuf| stem(path) == "profiles" && path.is_dir();
    let folder = entries(own)?.into_iter().find(is_it);
    let files = folder.map(|folder| entries(&folder)).transpose()?;
    let mut files = files.unwrap_or_default();
    files.retain(|file| has_end(file, "ini") && file.is_file());
    Ok(files)
}

/// Improved Camera has most of its settings in `Profiles/Default.ini`, because its own file says
/// `ProfileName=Default.ini`. Another profile does not count, so it is not shown.
fn profile(own: &Path, of: &Path) -> io::Result<Option<PathBuf>> {
    let mut all = profiles(own)?;
    if all.is_empty() {
        return Ok(None);
    }
    let name = own.file_name().unwrap_or_default().to_string_lossy();
    let main = as_spelled(path(of, &format!("{name}/{name}.ini")));
    let main = merged(&[text(&main).unwrap_or_default()], false);
    all.retain(|file| main.iter().any(|one| is_named(one, file)));
    Ok(all.pop())
}

fn is_named(setting: &Setting, file: &Path) -> bool {
    let name = file.file_name().unwrap_or_default();
    let value = setting.value.as_str();
    value.is_some_and(|value| name.eq_ignore_ascii_case(value))
}

/// How a menu that a plugin draws itself looks: `Interface/Lamp/styles.ini` of `Lamp.dll` or
/// `po3_Lamp.dll`.
fn looks(folder: &Path, of: &Path) -> io::Result<Vec<PathBuf>> {
    let plugins = plugins(of)?;
    let mut files = Vec::new();
    for path in entries(&folder.join("Interface"))? {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let name = name.to_lowercase();
        let is_own = |plugin: &String| {
            let before = plugin.strip_suffix(&name);
            before.is_some_and(|before| before.is_empty() || before.ends_with('_'))
        };
        if path.is_dir() && plugins.iter().any(is_own) {
            files.extend(entries(&path)?);
        }
    }
    files.retain(|file| has_end(file, "ini") && file.is_file());
    Ok(files)
}

/// The names of all SKSE plugins, in small letters and without their ending.
fn plugins(data: &Path) -> io::Result<Vec<String>> {
    let all = entries(&data.join("SKSE").join("Plugins"))?;
    let plugins = all.iter().filter(|file| has_end(file, "dll"));
    Ok(plugins.map(|file| stem(file)).collect())
}

fn has_end(file: &Path, end: &str) -> bool {
    file.extension()
        .is_some_and(|own| own.eq_ignore_ascii_case(end))
}

fn stem(file: &Path) -> String {
    let stem = file.file_stem().unwrap_or_default();
    stem.to_string_lossy().to_lowercase()
}

/// The text of a file, and of the one that wins over it.
fn both<'a>(
    files: &'a [PathBuf],
    file: &'a Path,
) -> impl Iterator<Item = Result<String, String>> + 'a {
    let custom = custom(files, file).map(PathBuf::as_path);
    [Some(file), custom].into_iter().flatten().map(text)
}

fn merged(texts: &[String], toml: bool) -> Vec<Setting> {
    let mut settings: Vec<Setting> = Vec::new();
    for Line { setting, .. } in texts.iter().flat_map(|text| lines(text, toml)) {
        let same = |old: &&mut Setting| old.id.eq_ignore_ascii_case(&setting.id);
        match settings.iter_mut().find(same) {
            // RaceMenu takes the main file then.
            Some(_) if setting.value == "" => (),
            Some(old) => (old.kind, old.value) = (setting.kind, setting.value),
            None => settings.push(setting),
        }
    }
    settings
}

/// `[Mults\Alchemy]` with nothing but `1 = 1.00`, which counts from level 1, is Alchemy below Mults.
/// More levels keep their own headline.
fn name_by_section(settings: &mut [Setting]) {
    let is_alone = |one: &Setting| {
        let is_first = ["0", "1"].contains(&&*one.title) && !one.group.is_empty();
        is_first
            && settings
                .iter()
                .filter(|other| other.group == one.group)
                .count()
                == 1
    };
    let alone: Vec<_> = settings.iter().map(is_alone).collect();
    for (one, _) in settings.iter_mut().zip(alone).filter(|(_, alone)| *alone) {
        let (above, name) = one
            .group
            .rsplit_once(['\\', '.'])
            .unwrap_or(("Other", &one.group));
        (one.title, one.group) = (name.to_owned(), above.to_owned());
    }
}

/// Some have Shift, Ctrl and Alt beside the key: `OpenKeyShift = 1`, or `ComboKey = 1` with an
/// explanation in which 1 is the left Shift.
fn note_held(settings: &mut [Setting]) {
    let is_combo = |one: &Setting| one.title.to_lowercase().contains("combo");
    // Of two, nobody can say which one belongs to a key.
    let combos = |group: &str| {
        let all = settings.iter().filter(|one| one.group == group);
        all.filter(|one| is_combo(one)).count()
    };
    let mut all = Vec::new();
    for (at, key) in settings.iter().enumerate() {
        if !matches!(key.kind, Kind::Key { combo: false, .. }) {
            continue;
        }
        let mut with = Vec::new();
        for other in settings.iter().filter(|other| other.group == key.group) {
            let title = other.title.to_lowercase();
            let rest = title.strip_prefix(&key.title.to_lowercase());
            let keys = match &other.kind {
                _ if rest.is_some_and(|rest| !rest.is_empty()) => {
                    let held = rest.and_then(chords::holds);
                    held.map(|key| vec![(1, key)]).unwrap_or_default()
                }
                Kind::Number { names, .. } if is_combo(other) && combos(&key.group) == 1 => {
                    let held =
                        |(number, name): &(i64, String)| Some((*number, chords::holds(name)?));
                    names.iter().filter_map(held).collect()
                }
                _ => continue,
            };
            if !keys.is_empty() {
                with.push((other.id.clone(), keys));
            }
        }
        all.push((at, with));
    }
    for (at, with) in all {
        // Those that are only for one key are on or off.
        let switches = with.iter().filter(|(_, keys)| keys.len() == 1);
        for (id, _) in switches {
            for one in settings.iter_mut().filter(|one| one.id == *id) {
                if let Some(0 | 1) = one.value.as_i64() {
                    one.kind = Kind::Toggle;
                    for value in [&mut one.value, &mut one.default] {
                        *value = value.as_i64().map(|on| on == 1).into();
                    }
                }
            }
        }
        settings[at].look.with = with;
    }
}

/// Whether the comments of these files say that keys are counted as in Windows.
fn about_keys(texts: &[String]) -> Option<bool> {
    let lines = texts.iter().flat_map(|text| text.lines().map(str::trim));
    let remarks: Vec<_> = lines.filter(|line| line.starts_with([';', '#'])).collect();
    comments::of_windows(&remarks.join("\n"))
}

/// Whether a setting can be added to these files. One that is there as a list, or twice, cannot.
fn is_missing(here: &[String], new: &Setting, toml: bool) -> bool {
    let start = |name: &str| {
        let name = name.trim_start_matches('[');
        name.split('.')
            .next()
            .unwrap_or_default()
            .trim()
            .to_lowercase()
    };
    let mut there = here.iter().flat_map(|text| ini::entries(text));
    !there.any(|old| {
        let section = old.section.eq_ignore_ascii_case(&new.group);
        // In TOML, `[a]` must not follow `a = {}`, `a.b = 1` or `[[a]]`.
        let taken = old.section.is_empty() && start(old.key) == start(&new.group)
            || old.section.starts_with('[') && start(old.section) == start(&new.group);
        section && old.key.eq_ignore_ascii_case(&new.title)
            || toml && !new.group.is_empty() && taken
    })
}

/// Adds the settings that only the file of the mod has, with their explanations.
pub fn add(data: &Path, first: &Path, name: &str) -> Result<(), String> {
    let files = files(data, data).map_err(|e| e.to_string())?;
    let first = self::files(first, data).map_err(|e| e.to_string())?;
    let (Some(file), Some(of_mod)) = (named(&files, name), named(&first, name)) else {
        return Err(format!("There is no file {name}."));
    };
    let toml = is_toml(file);
    let here = both(&files, file).collect::<Result<Vec<_>, _>>()?;
    let brought = both(&first, of_mod).collect::<Result<Vec<_>, _>>()?;
    let mut new: Vec<(&str, String)> = Vec::new();
    // The one that wins comes last.
    let all = brought.iter().rev().flat_map(|text| lines(text, toml));
    let mut added: Vec<Line> = Vec::new();
    for line in all.filter(|line| is_missing(&here, &line.setting, toml)) {
        if added
            .iter()
            .any(|old| old.setting.id.eq_ignore_ascii_case(&line.setting.id))
        {
            continue;
        }
        let (sign, equals) = if toml { ("#", " = ") } else { (";", "=") };
        let help = line
            .setting
            .help
            .lines()
            .map(|help| format!("{sign} {help}\n"));
        let text = help.collect::<String>() + line.key + equals + line.raw + "\n";
        match new
            .iter_mut()
            .find(|(section, _)| section.eq_ignore_ascii_case(line.section))
        {
            Some((_, all)) => all.push_str(&text),
            None => new.push((line.section, text)),
        }
        added.push(line);
    }
    let old = &here[0];
    let mut text = old.clone();
    for (section, new) in &new {
        // The last value of a section in TOML can be a list of several lines.
        text = ini::add(&text, section, new, toml);
    }
    let (before, after) = (lines(old, toml), lines(&text, toml));
    let there = |line: &Line| {
        let mut same = after.iter().filter(|new| new.setting.id == line.setting.id);
        same.any(|new| new.raw == line.raw)
    };
    if after.len() != before.len() + added.len() || !before.iter().chain(&added).all(there) {
        return Err(at(file, "The new settings of the mod do not fit into it."));
    }
    save(file, &text)
}

/// Puts a checked value into the file where it counts.
pub fn set(data: &Path, name: &str, setting: &Setting, input: &str) -> Result<(), String> {
    let id = &setting.id;
    // Not by a look through the folder, which takes long for hundreds of changes.
    let file = path(data, name);
    let customs = custom_names(&file).map(|custom| file.with_file_name(custom));
    if let Some(custom) = customs.into_iter().find(|custom| custom.is_file()) {
        let text = text(&custom)?;
        let mut lines = lines(&text, is_toml(&custom)).into_iter();
        if lines.any(|line| line.setting.id.eq_ignore_ascii_case(id)) {
            return change(&as_spelled(custom), setting, input);
        }
    }
    change(&file, setting, input)
}

fn change(file: &Path, setting: &Setting, input: &str) -> Result<(), String> {
    let id = &setting.id;
    let toml = is_toml(file);
    let old = text(file)?;
    let before = lines(&old, toml);
    let is_it = |line: &Line| line.setting.id.eq_ignore_ascii_case(id);
    let line = before.iter().find(|line| is_it(line));
    let line = line.ok_or(at(file, format!("It has no setting {id}.")))?;
    let mut value = written(line, input, toml, matches!(setting.kind, Kind::Key { .. }));
    if line.raw.is_empty() && !line.rest.is_empty() {
        value.push(' ');
    }
    let whole = format!("{value}{}", line.rest);
    let new = ini::set(&old, line.section, line.key, Some(&whole));
    // A text can hold something that ends it, or that starts another setting.
    let after = lines(&new, toml);
    let same = |(old, new): (&Line, &Line)| {
        let wanted = if is_it(old) {
            value.trim_end()
        } else {
            old.raw
        };
        old.setting.id == new.setting.id && new.raw == wanted
    };
    if before.len() != after.len() || !before.iter().zip(&after).all(same) {
        return Err(format!("{id} cannot have this value."));
    }
    save(file, &new)
}

/// `of` has the plugins that they belong to.
fn files(folder: &Path, of: &Path) -> io::Result<Vec<PathBuf>> {
    let mut files = entries(&folder.join("SKSE").join("Plugins"))?;
    files.retain(|file| (has_end(file, "ini") || is_toml(file)) && file.is_file());
    let of_plugin = of_plugin(folder, of, &["ini", "toml"])?;
    files.extend(
        of_plugin
            .into_iter()
            .filter(|file| name(file).contains('/')),
    );
    files.extend(looks(folder, of)?);
    Ok(files)
}

/// Many plugins read `Name_custom.ini` after `Name.ini`, for the changes of the user. It wins.
fn custom<'a>(files: &'a [PathBuf], file: &Path) -> Option<&'a PathBuf> {
    let customs = custom_names(file);
    let is_it = |one: &&PathBuf| {
        let name = one.file_name().unwrap_or_default();
        let is_named = |custom: &String| name.eq_ignore_ascii_case(custom);
        customs.iter().any(is_named) && one.parent() == file.parent()
    };
    files.iter().find(is_it)
}

pub const EMPTY: &str = "It is empty.";

/// With the capitals that it has in its folder. Windows would give it those of a new name.
fn as_spelled(file: PathBuf) -> PathBuf {
    let folder = file.parent().and_then(|folder| fs::read_dir(folder).ok());
    let mut all = folder.into_iter().flatten().flatten();
    let name = file.file_name().unwrap_or_default();
    all.find(|one| one.file_name().eq_ignore_ascii_case(name))
        .map_or_else(|| file.clone(), |one| one.path())
}

fn custom_names(file: &Path) -> [String; 4] {
    let text = |part: Option<&OsStr>| part.unwrap_or_default().to_string_lossy().into_owned();
    let (name, end) = (text(file.file_stem()), text(file.extension()));
    // As `TheosRenderPipeline.User.ini`.
    ["_custom", "_user", ".custom", ".user"].map(|whose| format!("{name}{whose}.{end}"))
}

fn is_toml(file: &Path) -> bool {
    has_end(file, "toml")
}

fn text(file: &Path) -> Result<String, String> {
    let bytes = fs::read(file).map_err(|e| at(file, e))?;
    let text = letters::read(&bytes).ok_or(at(file, "It is no text, so it is not shown."))?;
    if is_toml(file) && (text.contains("\"\"\"") || text.contains("'''")) {
        return Err(at(
            file,
            "It has texts of several lines, so it is not shown.",
        ));
    }
    Ok(text)
}

fn lines(text: &str, toml: bool) -> Vec<Line<'_>> {
    let all = ini::entries(text);
    // Where the windows of a plugin stood in the game. ImGui writes that down, and nobody sets it.
    if text.lines().any(|line| line.starts_with("[Window][")) {
        return Vec::new();
    }
    let place = |e: &ini::Entry| (e.section.to_lowercase(), e.key.to_lowercase());
    let mut times = HashMap::new();
    for entry in &all {
        *times.entry(place(entry)).or_insert(0) += 1;
    }
    // Keys that are there twice are a list of rules, or nobody can say which one counts.
    let once = all.iter().filter(|entry| times[&place(entry)] == 1);
    once.filter_map(|entry| line(entry, toml)).collect()
}

fn line<'a>(entry: &ini::Entry<'a>, toml: bool) -> Option<Line<'a>> {
    let &ini::Entry {
        section,
        key,
        value,
        ..
    } = entry;
    if comments::is_mark(key) {
        return None;
    }
    let end = if toml {
        // `[[name]]` is one of many, and other signs in a key mean that this is a part of a list.
        let plain = |c: char| c.is_ascii_alphanumeric() || "_-.".contains(c);
        if section.starts_with('[') || !key.chars().all(plain) {
            return None;
        }
        toml_end(value)?
    } else if value.starts_with(';') {
        0
    } else {
        let is_plain = |text: &str| {
            let is_switch = ["true", "false"].contains(&&*text.to_lowercase());
            is_switch || text.parse::<f64>().is_ok()
        };
        let comment = value.match_indices([';', '#']).filter(|(at, sign)| {
            let before = &value[..*at];
            // A text can have `#` in it.
            before.ends_with([' ', '\t']) && (*sign == ";" || is_plain(before.trim_end()))
        });
        comment.map(|(at, _)| at).next().unwrap_or(value.len())
    };
    let raw = value[..end].trim_end();
    let rest = &value[raw.len()..];
    let mut help = entry.comment.clone();
    help.push(rest.trim().trim_start_matches([';', '#']).trim());
    help.retain(|line| line.contains(char::is_alphanumeric));
    let (kind, value) = kind((section, key), raw, toml, &help.join("\n"))?;
    let letters = |text: &str| -> String {
        let all = text.chars().filter(|c| c.is_alphabetic());
        all.flat_map(char::to_lowercase).collect()
    };
    // Without lines, and without the name of the section once more.
    let about = entry.about.iter().filter(|line| {
        let line = letters(line);
        !line.is_empty() && line != letters(section)
    });
    let about: Vec<_> = about.copied().collect();
    Some(Line {
        section,
        key,
        raw,
        rest,
        setting: Setting {
            id: if section.is_empty() {
                key.into()
            } else {
                format!("{key}:{section}")
            },
            group: section.into(),
            title: key.into(),
            help: help.join("\n"),
            place: Place::Plugin,
            kind,
            value,
            default: Value::Null,
            missing: false,
            kept: None,
            failed: None,
            why: None,
            needs: None,
            look: Look {
                about: about.join("\n"),
                ..Look::default()
            },
        },
    })
}

/// Where a value ends. `None` for lists and tables.
fn toml_end(value: &str) -> Option<usize> {
    let quote = value.chars().next()?;
    let end = match quote {
        '[' | '{' => return None,
        '"' | '\'' => {
            let mut escaped = false;
            let mut inside = value.char_indices().skip(1);
            let (end, _) = inside.find(|&(_, c)| {
                let end = c == quote && !escaped;
                escaped = c == '\\' && quote == '"' && !escaped;
                end
            })?;
            end + 1
        }
        _ => value.find(['#', ' ', '\t']).unwrap_or(value.len()),
    };
    let rest = value[end..].trim_start();
    (rest.is_empty() || rest.starts_with('#')).then_some(end)
}

fn kind((section, key): (&str, &str), raw: &str, toml: bool, help: &str) -> Option<(Kind, Value)> {
    // As in `bOn` and `iSize`.
    let starts = |with: &[char]| {
        key.strip_prefix(with)
            .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_uppercase()))
    };
    // `b2HWeapon` too, but `b1` can be the blue of a colour.
    let is_bool = starts(&['b'])
        || key.starts_with('b')
            && key[1..].starts_with(|c: char| c.is_ascii_digit())
            && key[2..].starts_with(|c: char| c.is_ascii_uppercase());
    let on = raw.eq_ignore_ascii_case("true") || raw == "1" && is_bool;
    if on || raw.eq_ignore_ascii_case("false") || raw == "0" && is_bool {
        return Some((Kind::Toggle, on.into()));
    }
    if let Some(on) = comments::on_or_off(key, raw, help).filter(|_| !toml) {
        return Some((Kind::Toggle, on.into()));
    }
    if let Some(order) = order((section, key), raw, help) {
        return Some((Kind::Color, packed(raw, order).into()));
    }
    // `iColor=100000` is a number, and `0x100000` is not.
    let is_number = starts(&['i', 'u', 'f']) && !raw.starts_with("0x");
    if let Some(color) = color((section, key), raw, toml, help).filter(|_| !is_number) {
        return Some((Kind::Color, format!("#{}", color.to_lowercase()).into()));
    }
    // An ID, which would be rounded as a number.
    if raw.len() > 15 && raw.bytes().all(|b| b.is_ascii_digit()) {
        return (!toml).then(|| (Kind::Text, raw.into()));
    }
    if let Ok(number) = raw.parse::<i64>() {
        // An INI file with "1" can mean 1.0. TOML has two kinds of numbers.
        let whole = toml || starts(&['i', 'u']);
        return Some((Kind::number(whole), number.into()));
    }
    if let Some(number) = raw.parse::<f64>().ok().filter(|n| n.is_finite()) {
        return Some((Kind::number(false), number.into()));
    }
    if let Some(code) = comments::code(raw).filter(|_| toml) {
        return Some((Kind::number(true), code.into()));
    }
    let text = match raw.strip_prefix('\'') {
        _ if !toml => raw.to_owned(),
        Some(text) => text.strip_suffix('\'')?.to_owned(),
        // The escapes of TOML are nearly those of JSON. What is no text, such as a date, fails.
        None => serde_json::from_str(raw).ok()?,
    };
    Some((Kind::Text, text.into()))
}

/// The digits of `#ff8000`, or of `FF8000`, `0xFF8000` and `255 128 0` if something says that it is
/// a colour.
fn color((section, key): (&str, &str), raw: &str, toml: bool, help: &str) -> Option<String> {
    let text = raw.trim_matches(['"', '\'']);
    let is_in = |text: &str| text.contains("color") || text.contains("colour");
    let (section, help) = (section.to_lowercase(), help.to_lowercase());
    let key = key.to_lowercase();
    // Else, `0x012EB7` can be the ID of something that has a colour.
    let is_said = is_in(&section) || is_in(&help) && help.contains("rgb");
    let is_named = is_in(&key) || key.contains("rgb") || text.starts_with("0x") && is_said;
    // As below `[Colors]`, where four numbers are nothing else.
    if let Some(parts) = channels(text).filter(|_| is_named || is_in(&section)) {
        return Some(parts.iter().map(|part| format!("{part:02x}")).collect());
    }
    let digits = match text.strip_prefix('#') {
        Some(digits) => digits,
        None if is_named && !toml && text.starts_with("0x") => &text[2..],
        // A number of TOML is no color.
        None if toml && text == raw => return None,
        None if is_named || is_in(&section) || help.contains("rrggbb") => text,
        None => return None,
    };
    // With two more, the last ones say how much one can see through it.
    let is_long = text.starts_with('#') && digits.len() == 8;
    let is_color = (digits.len() == 6 || is_long) && digits.chars().all(|c| c.is_ascii_hexdigit());
    is_color.then(|| digits.to_owned())
}

/// How the bytes stand in a colour that is one number, from the first to the last. In those of ImGui,
/// as `0xFF0080FFu`, red is the last one. Others say it in their name or explanation.
fn order((section, key): (&str, &str), raw: &str, help: &str) -> Option<&'static str> {
    let [section, key, help] = [section, key, help].map(str::to_lowercase);
    let is_in = |text: &str| {
        ["color", "colour", "rgb"]
            .iter()
            .any(|word| text.contains(word))
    };
    if !is_in(&key) && !is_in(&section) {
        return None;
    }
    let is_hex = |text: &str, count| {
        text.len() == count && text.bytes().all(|byte| byte.is_ascii_hexdigit())
    };
    let digits = raw.strip_prefix("0x");
    if digits
        .and_then(|all| all.strip_suffix('u'))
        .is_some_and(|all| is_hex(all, 8))
    {
        return Some("abgr");
    }
    let is_long = digits.is_some_and(|all| is_hex(all, 8));
    let number: u32 = raw.parse().ok().filter(|number| *number > 1).unwrap_or(0);
    let all = [
        ("argb", "aarrggbb"),
        ("abgr", "aabbggrr"),
        ("rgba", "rrggbbaa"),
    ];
    let said = all
        .iter()
        .find(|(short, long)| key.contains(short) || help.contains(long));
    if let Some((order, _)) = said.filter(|_| is_long || number > 0) {
        return Some(order);
    }
    // As `5360844` with `the default is 0x51CCCC`.
    let mut words = help.split(|c: char| !c.is_ascii_alphanumeric());
    let has_code = words.any(|word| word.strip_prefix("0x").is_some_and(|all| is_hex(all, 6)));
    (has_code && (1..=0xff_ffff).contains(&number)).then_some("rgb")
}

fn packed(raw: &str, order: &str) -> String {
    let digits = raw.trim_start_matches("0x").trim_end_matches('u');
    let base = if raw.starts_with("0x") { 16 } else { 10 };
    let number = u32::from_str_radix(digits, base).unwrap_or(0);
    let bytes = number.to_be_bytes();
    let bytes = &bytes[4 - order.len()..];
    let mut color = String::from("#");
    for one in "rgba".chars().filter_map(|one| order.find(one)) {
        color += &format!("{:02x}", bytes[one]);
    }
    color
}

/// Red, green, blue and sometimes how much one can see through it, as in `255 128 0 255`.
fn channels(text: &str) -> Option<Vec<u8>> {
    let parts = text.split([' ', ',', '\t']).filter(|part| !part.is_empty());
    let all: Option<Vec<u8>> = parts.map(|part| part.parse().ok()).collect();
    // With 1 as the most, it is white in `1 1 1`, and not nearly black.
    let is_share = |all: &[u8]| all.iter().max() == Some(&1);
    all.filter(|all| (3..=4).contains(&all.len()) && !is_share(all))
}

/// A checked value in the way in which the old one is written.
fn written(line: &Line, input: &str, toml: bool, is_key: bool) -> String {
    let old = line.raw.trim_matches(['"', '\'']);
    let order = order((line.section, line.key), line.raw, &line.setting.help).unwrap_or_default();
    match line.setting.kind {
        // Nobody knows what such a plugin does with -1.
        _ if is_key
            && ["-1", "0"].contains(&input)
            && comments::wants_big_number(&line.setting.help) =>
        {
            "1000000".into()
        }
        Kind::Toggle if ["0", "1"].contains(&line.raw) => input.into(),
        Kind::Toggle => {
            let (on, off) = match &*line.raw.to_lowercase() {
                "on" | "off" => ("on", "off"),
                "yes" | "no" => ("yes", "no"),
                _ => ("true", "false"),
            };
            let word = if input == "1" { on } else { off };
            let mut letters = line.raw.chars().map(|c| c.is_ascii_uppercase());
            match (letters.next(), letters.next()) {
                (Some(true), Some(true)) => word.to_uppercase(),
                (Some(true), _) => word[..1].to_uppercase() + &word[1..],
                _ => word.into(),
            }
        }
        // Some plugins refuse a whole number where they want another one.
        Kind::Number { .. } if line.raw.contains('.') && !input.contains('.') => {
            format!("{input}.0")
        }
        Kind::Color if channels(old).is_some() => {
            let is_digit = |c: char| c.is_ascii_digit();
            let gap = old.trim_start_matches(is_digit);
            let gap = &gap[..gap.find(is_digit).unwrap_or(0)];
            let color = input.parse::<u32>().unwrap_or(0).to_be_bytes();
            let count = channels(old).map_or(4, |all| all.len());
            let parts: Vec<_> = color[4 - count..].iter().map(u8::to_string).collect();
            line.raw.replace(old, &parts.join(gap))
        }
        Kind::Color if !order.is_empty() => {
            let color = input.parse::<u32>().unwrap_or(0).to_be_bytes();
            let color = &color[4 - order.len()..];
            let bytes = order.chars().filter_map(|one| "rgba".find(one));
            let new = bytes.fold(0, |all, at| all << 8 | u32::from(color[at]));
            match old.strip_prefix("0x") {
                Some(digits) if digits.contains(|c: char| c.is_ascii_lowercase() && c != 'u') => {
                    format!("0x{new:08x}{}", &digits[8..])
                }
                Some(digits) => format!("0x{new:08X}{}", &digits[8..]),
                None => new.to_string(),
            }
        }
        Kind::Color => {
            let digits = old.trim_start_matches('#').trim_start_matches("0x");
            let is_small = digits.contains(|c: char| c.is_ascii_lowercase());
            let color = input.parse::<u32>().unwrap_or(0);
            let width = digits.len();
            let new = if is_small {
                format!("{color:0width$x}")
            } else {
                format!("{color:0width$X}")
            };
            line.raw.replace(digits, &new)
        }
        // Beside a comment, `0x1F` is a key and not a text.
        Kind::Text if is_key && comments::code(old).is_some() => {
            let width = old.len() - 2;
            let new = match input.parse::<u32>() {
                Ok(code) if old[2..].contains(|c: char| c.is_ascii_lowercase()) => {
                    format!("{}{code:0width$x}", &old[..2])
                }
                Ok(code) => format!("{}{code:0width$X}", &old[..2]),
                // -1 is no key.
                Err(_) => input.into(),
            };
            line.raw.replace(old, &new)
        }
        Kind::Text if toml => Value::from(input).to_string(),
        _ => input.into(),
    }
}
