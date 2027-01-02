# Companion tools for Atrium

Four programs beside Atrium, with two parts for the game. Atrium starts them and has a window for each: **Outfit builder**, **NPC clothing**, **NPC looks** and **Mod settings**. They are under GPL-3.0 like Atrium.
[DEVELOPMENT.md](../DEVELOPMENT.md) describes the windows, and [LINKS.md](LINKS.md) how the tools work together.

Everything about bodies, skin and clothes is for adult NPCs only. Children are left out in the code itself, with tests, and no setting changes that.

| Folder     | What it is                                                                                                                                                                                                                                             | State                                                                                                                                                      |
| ---------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ---------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `outfits`  | Builds all clothing for the body that is installed, as BodySlide does                                                                                                                                                                                  | Tested on Mac and Windows with made-up files. On the Mac, 25 real slider sets came out the same as with the code of BodySlide. Never tried in the game     |
| `settings` | Shows and changes the settings of mods with a menu in the game, and the files of SKSE plugins, while the game is closed                                                                                                                                | Tested on Mac and Windows with made-up files, and on the Mac with the menus of twelve public mods and 144 public settings files. Never tried with the game |
| `plugins`  | Reads plugins of Skyrim SE for the other tools, and gives out only NPCs that are surely adults                                                                                                                                                         | Tested with made-up plugins                                                                                                                                |
| `clothing` | Rules for which adult NPC wears what, by day and by night, with single pieces and weapons. Combines single pieces of mods into outfits. A preview, the file for SPID, and a small plugin if it is needed. Also finds rules of all mods that do nothing | Tested with made-up plugins, and on the Mac with public rule files. Never tried with SPID or in the game                                                   |
| `looks`    | Checks whether body, skin, skeleton and presets of adult NPCs fit together, and gives them shapes, skins and tattoos by rules, with our own engine in the game or with OBody NG and OSkin NG                                                           | Tested on Mac and Windows with made-up files, and on the Mac with a few real bodies and skeletons. Never tried on a complete Data folder or in the game    |

## Everything in one folder

Atrium shows a tool as soon as its program is beside it. `together/pack.ps1` puts that folder together: Atrium, the four programs, `AtriumLooks.dll` and
`AtriumSettings.dll`, and the licences. GitHub does it in [each run](../DEVELOPMENT.md#tests-and-builds-on-github), as the download `atrium-windows`.

GitHub also starts that Atrium on Windows in a made-up world and works with each tool as a user does. The download `pictures` has what it saw.

- `together/world.py`: a game with 300 people, about 30 mods, and a library with all of it deployed. Nothing in it comes from Skyrim or a mod.
- `together/bodies.py`: two plain bodies with sliders for that world, and on a Mac a script in place of BodySlide, for the outfits that only BodySlide can build.
- `together/look.mjs`: starts Atrium, presses its buttons with real clicks, and fails if a page has an error.

On a Mac, `cargo build` puts the programs beside the Atrium that `npm run desktop` starts. The parts for the game are only built on Windows.

## outfits

```
cargo test
cargo run -p atrium-outfits -- plan  <Data folder> [<output folder>]
cargo run -p atrium-outfits -- build <Data folder> <output folder>
cargo run -p atrium-outfits -- shape <Data folder> <output folder> <mesh> <file>
```

`plan` changes nothing. `build` writes into the output folder. It does the work of BodySlide itself, and what it makes is the same, byte for byte apart from the order of the parts in the file. So nobody has to install BodySlide, and 1,000 outfits take some seconds.
A few sets have something that it does not know, such as a very old project, or a mesh of a kind that nobody tried here. BodySlide 6.1 or newer builds these, if it is there. With `--alone` it does not start: then these sets stay new, and `bodySlide` in the JSON object says how many they are. Without BodySlide, `causes` says what to install.
For BodySlide, `build` writes one file into the Data folder, `CalienteTools\BodySlide\SliderGroups\Atrium build.xml`.
Only while BodySlide runs, there is a second one beside it, `CalienteTools\BodySlide\Atrium preset.xml`, with the chosen preset, and if several sets have the same name, the folder `SliderSets\Atrium build`. BodySlide only reads the first of these, so the others are in there as `<name> (2)` and so on.
If parts are left out, `BuildSelection.xml` has a line for each of them during the build. The file of the user is `BuildSelection.xml.before` meanwhile, and comes back after it, also after a build that was stopped.
It builds only what has changed since the last build in the same output folder. With that folder, `plan` says whether a build is needed.
`shape` writes one mesh into the file as a build would make it for a heavy body, without BodySlide, so that a window can show it before that. It moves the points as the sliders of the preset do, and cuts off what a build cuts off. The light on it is that of the mesh before. It writes nothing and ends with 0 if it cannot tell, such as for a mesh of the older Skyrim.
`figures` and `figure` say what shapes look like on the installed body, as in NPC looks below. They take a file with a line for each: the body, a tab, and the preset. After another tab can come how heavy somebody is, from 0 to 100; without it they are heavy, as BodySlide shows a preset. Nothing of one that is not there.

Nothing has to be chosen. The builder takes a body, a preset and one of the sets that make the same mesh by itself, and says what told it.
`--body`, `--preset` and `--set <name of the set>` change that. `--prefer <type>` is for all clothes that come with and without something: `physics`, `skimpy` or `heels`, or `no-physics`, `no-skimpy` or `no-heels`.
The names of the sets tell which one is which, and for physics the mesh comes first. If two of these rules disagree, the first of the three counts. `--set` counts more than a rule, and a rule more than everything that the builder looks at by itself.
`--leave <mesh>` does not build a mesh, so it stays as its mod made it. `--answers <file>` is for many of these two, since a command on Windows has room for about 600: each line has `set` or `leave`, a tab, and the name. A line with `off`, the name of a set and one of its parts, each after a tab, leaves that part out of it.
Only parts over the clothes can be left out, such as a hood, a belt or pouches, and only those that BodySlide itself offers. The words in `src/parts.rs` say which, and no option changes that. `--mods <file>` has a line for each file of BodySlide and each mesh that can be worn (`_1.nif`), the file in Data, a tab, and its mod. A later mod wins. With meshes in it, the builder does not search the folder for them.
`--plugins <file>` names the active plugins in the order of the game. With it, clothes that are only in an archive follow the body like those in a folder: first the meshes of the game itself, then the `.bsa` beside each plugin, and the last one wins. All clothes of the game were made for its own body, so they follow also if they show no skin, such as armour. For those of a mod, skin has to show it, or nearly all of it lies where the game has it, as in a mod that only mends the game. `mods` in the JSON object names the mod for each mesh in an archive that stays as it is. Archives of the older Skyrim are left out.
Clothes that no set makes can follow the body too, if their mesh has the skin of the installed body. The builder looks in which shape that skin is (the finished body, or a preset of its mod), moves the cloth back from there, and gives it the sliders of the body: each point goes along with the nearest skin. This needs an output folder and `--beneath`, or it could take its own meshes for those of the mod.
In a test with public clothes that do have files for BodySlide, the result without these files was on average up to 1 mm off. Clothes for a body that is not in `src/known.txt`, clothes of a mod that brings a body of its own, and everything for children stay as they are, and `noFiles` names them. Gloves, boots and hats without skin of the body stay too. `Atrium clothes.txt` in the output folder keeps what was found out, so only new meshes are read again.
Outfits that only have files for another body are brought to the own one, between CBBE, 3BA, UNP and BHUNP. `without` names those of all other bodies. CBBE and UNP have a shape in common, to about 1.4 mm: that of the sliders `7B Lower` and `7B Upper` in the one, and `7B Bombshell High` in the other. The builder makes the outfit in this shape with its own sliders, puts the skin of the installed body where it had some, and then treats it like finished clothes that fit (`src/via.rs`). Gloves and boots without these sliders are taken as they are, since arms and legs are much the same.
In a test with public clothes that went from CBBE to BHUNP and back, the result was on average 1 to 3 mm off. Hands and feet in such an outfit stay those of the other body. The new skin moves with the bones of the one that was there, so it does not swing through cloth that hangs still, and at the neck, the wrists and the ankles it moves as the own body does. `via` in the JSON object names the body that an outfit is from.
`--preset Mine` is for every body that has a preset with this name, and `--preset 3BA=Mine` only for 3BA.
With OBody NG, AutoBody AE or our own engine `AtriumLooks.dll` neither counts: these add the shape in the game, so the mesh is built without one.
A body without any preset is built without one too, and `guessed` says so.
Some mods bring a shape twice, such as `CBBE Curvy` and `CBBE Curvy (Outfit)`. Then the body, its hands and its feet get the first and all clothes the second, and only the first is offered. `--preset "CBBE Curvy (Outfit)"` uses that one for everything.

For Atrium: `--beneath <file>` has a line for each mesh in the Data folder that is from the last build or from PGPatcher, `<mesh>`, a tab, and the file of the mod below it or nothing.
With `--until-closed`, a build and BodySlide end as soon as the input of the program is closed. What is finished then stays, and the next build only does the rest.
`--free <bytes>` is the space left on the drive. A build that needs more than that does not start, and says how much it needs.
The meshes in the output folder can be links to files somewhere else, as Atrium makes them, and read-only. The builder puts new files in their place and never writes into them, and BodySlide gets a copy of each that it will write.
During a build, `Atrium progress.txt` in the output folder says how far it is, such as `137 412`.

`--json` writes one object for a page in Atrium: `needed`, `installed` (the bodies to choose from, for women and for men), `automatic` (the body that is taken without an answer, for women and for men, `name` and `why`),
`builds` (`body`, `preset`, `automatic`, `presets`, `from` with the mod of each, `pairs` with the other preset that clothes get, `sizes` with how much more room each gives the body than it has without a preset, in percent, or less if below zero, `kinds` with the type of each in the words of NPC looks, such as "Athletic · Toned", `sets`, `changed`), `choices` (sets for the same `mesh`: `chosen`, `automatic`, `sets`, `versions` with what is different in each name, `from`, `shapes` with the mesh in Data that each starts from, if it is there; `why` is `null` if nothing told which one is right), `types` (how many of these come with and without each of the three types), `fsmp` (whether the mod for physics is there),
`failed` (`set`, `why` from BodySlide's log, or `null`; also after a build in which nothing worked, if the log has a reason), `causes` (each reason for that once: `why`, `fix`, `mod`, `sets`), `guessed` (`set`, `why`, `mesh`), `through` (where the shape let the body come through an outfit that covered it before: `set`, `mesh`, `where`, and as `size` how many square centimetres are left, or 0 if it is repaired; the worst first), `without` (`mesh`, `sets`), `withoutGame` (bodies for which the clothes of the game itself have no version), `left` (what `--leave` named, in the same spelling: `mesh`, `sets` with the one first that would be built, its `mod`, and `bare` if the mod has no finished mesh, so nobody sees it),
`pieces` (everything that is built: `set`, `mesh`, `mod`, the `body` that it is built for, and `why` it has to be built, if it has to: `new`, `changed`, `shape` for another preset, `stopped`, or `gone` if its mesh is not there any more, `parts`, if any can be left out: their names in BodySlide, and one to read for each, and `shape`, the mesh in Data that it starts from, as long as no mesh of it is finished, and `fitted` if it has no files for BodySlide), `bodySlide` (how many a build with `--alone` left for BodySlide), `unknownBodies`, `noFiles`, `children`, `twice` and `unreadable` (outfits whose name cannot be read, and files without their end, such as `Coats.osp`: nothing in these is built, and BodySlide does not read them either).
Beside each `mesh` can be a `part`, for a symbol: `body`, `boots`, `gloves`, `helmet` or `cloak`. The words in the name of the mesh and of its set tell it, and it is not there if they do not.
`needed` and `changed` are `null` without an output folder. `noFiles` is clothing that no slider set makes, that has no
morphs, and that could not be fitted. It is `null` without an output folder, because all meshes are read for it.

- `src/xml.rs`: a reader for the XML of BodySlide that accepts the faults BodySlide accepts
- `src/bodies.rs`: the bodies, how to recognise them, whose clothing they can use, and the rule about children
- `src/project.rs`: reads BodySlide's folder and writes the group file
- `src/plan.rs`: chooses the set for each mesh, and the preset
- `src/types.rs`: the types of versions, such as with and without physics, and the rules for them
- `src/nif.rs`: reads the names in a mesh, to see which version of it is installed
- `src/state.rs`: remembers what each mesh was built from
- `src/parts.rs`: says whether a mesh is boots, gloves, a helmet, a cloak or a piece for the body, and which parts of an outfit can be left out
- `src/causes.rs`: says in plain words why sets were not built
- `src/game.rs`: whether the clothes of the game itself have a version for the body, and the clothes that are only in archives. It reads the archives with `looks/src/archives.rs`
- `src/size.rs`: how much slimmer or fuller a preset makes the body, and what it looks like (`looks/src/figure.rs` and `form.rs`). It reads the surface of the body with `looks/src/nif.rs`, and the sliders of any set
- `src/shape.rs`: the mesh that a build will make, and where each point of it goes
- `src/fit.rs`: finds clothes without files for BodySlide that were made for the installed body, and gives them its sliders. Clothes for the body of the game itself, UNP, UNPB, UNPC, 7B and the first CBBE follow CBBE, 3BA and BHUNP too, and those for the men of the game follow HIMBO. `src/known.txt` says with which sliders a body looks like another one, to 1 to 5 mm on average. Where the clothes show skin, it says the rest
- `src/make.rs`: builds a set: its points, their light, what is cut off, and the file with its morphs. How is taken from [BodySlide](https://github.com/ousnius/BodySlide-and-Outfit-Studio) (GPL-3.0, read at `ab89954`)
- `src/blocks.rs`: a mesh that can be changed and written again, as in [nifly](https://github.com/ousnius/nifly), the library of BodySlide (GPL-3.0, read at `47993ec`)
- `src/through.rs`: puts skin that comes through an outfit after a build back below the cloth, by up to 4 cm, and says what is left. It compares each point of the skin with the cloth above it, in the shape of its maker and in the chosen one. It only changes a finished mesh if every point of it is where the sliders say
- `src/json.rs`: writes JSON
- `src/main.rs`: the command line, starting BodySlide, and the check of the result

`tests/made` has a small mesh of bent plates that a script made, with sliders, and what the code of BodySlide itself makes of it. A test compares both. `tests/made/fit` has a tube as a body, and a wider one around it as a dress. `other.osp` there has the same dress for another body, which is thinner and has other points.

It uses no packages.

## settings

```
cargo run -p atrium-settings -- list  <Data folder> [<first>]
cargo run -p atrium-settings -- set   <Data folder> <mod> <setting> <value> [<first>]
cargo run -p atrium-settings -- reset <Data folder> <mod> <setting> [<first>]
cargo run -p atrium-settings -- change <Data folder> <list> [<first>]
cargo run -p atrium-settings -- keep  <Data folder> <mod or ""> <setting or ""> <true or false>
cargo run -p atrium-settings -- take  <Data folder> <true or false>
cargo run -p atrium-settings -- forget <Data folder> <mod>
cargo run -p atrium-settings -- make  <output folder>
```

`change` does many at once. `<list>` is a JSON file with `[mod, setting, value or null for a reset, whether it was missing]` for each, and the answer has `null` or the reason of the refusal for each. Atrium only uses this one.

`list` prints JSON, for a window in Atrium. The menus are read as MCM Helper reads them. An SKSE plugin has the name of its file, such as `EngineFixes.toml`,
and no default that this tool could know.

`<first>` is a folder like Data with the settings files as their mods brought them. With it, the defaults of SKSE plugins are known, and `list` also has the settings that only the file of the mod has,
such as after an update, as `missing`. `set` adds all of them to the file that is there when one of them is changed. A collection can have a mod with the settings of its author, also for the menus
of other mods and for every save. Then these are the defaults, and `reset` goes back to them. `needs` says which switch has to be on for a setting to count, as the game greys it
out or hides it otherwise: the ID of a switch, `{"not": …}`, `{"any": […]}`, or null for what only the game knows.

A setting of a menu for which its mod brings no value is null. It can be set, since MCM Helper takes what is in the file of the user.

`game` has the keys that Skyrim uses, from its `controlmap.txt` and `ControlMap_Custom.txt`, and those of ENB and ReShade (`by`), from `[INPUT]` in `enblocal.ini` and `ReShade.ini` beside the game. They are only shown.

Four things say how a menu shows a setting in the game: `at` is its place in the two columns, `head` that of its headline, `format` how a number is written, and `clears` is there for a key that can be taken away.

Of the plugins, the INI and TOML files directly in `SKSE\Plugins` are read, and those that belong to a plugin by their names: beside `Lamp.dll` also `Lamp.json`, `Lamp\Lamp.json` and files in `Lamp` with a name
like `Settings`, `Config` or `Controls`. Of the INI files in `Lamp\Profiles`, only the one that `Lamp\Lamp.ini` names is read, as Improved Camera does it. If there is a `Name_custom.ini` or `Name_user.ini`, also with a dot, beside `Name.ini`, both are one mod, and the custom one wins. If the plugin has a menu of MCM Helper with its name too, a setting that is in both is only shown in the menu: what the menu saves is read last. The rest of the file is called `Lamp: more`. One that is different in the file while nobody changed the menu stays, since it counts. Left out are lists, tables that repeat, keys that are there twice, and
TOML files with texts of several lines. A file in UTF-16 or from an old editor stays as it is written: such an old one can only get plain letters, and those that it has already.

A comment in these files can say more about a number, and then the number has it too: `names` for `0 - off, 1 - player only`, `limits` for `Range 0.5 - 3.0`, the kind `key` for a
"DirectInput scan code", also one like `0x2A`, for one that Windows counts in its own way, such as `0x24 is Home`, and `toggle` for `0 = off, 1 = on` or a name such as `EnableRain`. `#ff8000` is a `color`, and `FF8000`, `0xFF8000` or `255 128 0` too if the name says so. For `0xFF8000`, an explanation with RGB is enough. What only says how a plugin reads its file, such as `Version`, is left out.
A key can also have names, as in `RCtrl+N`, those of the library CLibUtil, and a button of a controller is a number with `names`. The comment stands above a value, or below it if the whole file has it that way. A comment can be old, so other numbers are never refused.
For a text, `words` are what it can be, as in `Options: Hold, Press, OFF` or one below the other, if the one that is there now is one of them. Another text is still possible.

Three other kinds of files are read too:

- **JSON** that belongs to a plugin by its name and has at most 300 settings, and `CommunityShaders\SettingsUser.json`, `QuickLootIE\DefaultConfig.json`, `SmoothCam.json`, the two of FSMP and that of Modex. Most other JSON files are rules and data. A change replaces one value, and every other byte stays, also comments.
  FSMP reads `userConfigs.json` after `configs.json`, which an update replaces, so changes only go into the first one. Since version 2, Community Shaders only writes down what somebody changed. Then the mod is `partly` there.
  Community Shaders and some other plugins count keys as Windows does, and here they have the numbers of SKSE, as everywhere. Keys that are held together are one value, such as `42+47` for Left Shift and V,
  if one setting has them all (`combo`). If settings beside a key say what is held with it, `with` names them: the ID of each, and the key for each of its values.
- **Pages of dMenu**, `dMenu\customSettings\*.json`. They describe settings in an INI file with names, limits and defaults, as a menu does, so these are not shown a second time from the file itself.
  Such a mod has the name `dMenu/<page>.json`, and `file` says where its settings are. Without the INI file, the first change writes one with all defaults, as dMenu does. A page that leads out of `SKSE\Plugins` is refused.
  Its groups are below each other, as in the game. Only if they have more than 12 settings each on average, they are pages.
- **A second file with what a mod starts with**, such as `Styles.defaults.ini` or `Styles.factory.ini` beside `Styles.ini`. Its values are the defaults, and go before those that a page names. From the file itself only those settings are shown that the other one does not have.
- **How a menu looks that a plugin draws itself:** the INI files in `Data\Interface\Lamp` of `Lamp.dll` or `po3_Lamp.dll`, as Photo Mode and Floating Subtitles have them, and Modex's `Interface\Modex\user\settings.json`. Such a mod has the path from Data as its name.
- **Damaged files:** if a file cannot be read or is empty, although the one of its mod can be, the mod has no pages, and `damaged` says why. `reset <mod> ""` puts back the file of the mod. The damaged one stays beside it, with `.damaged` at its end.
- **Ready-made choices:** files of the same form in a folder beside the settings that has `preset` in its name, as `configsPresets\Quality.json` of FSMP. `presets` has them, each with the settings that it names and the mod has. Keys are never among them.

- `src/ini.rs`: INI files, changing one line and keeping the others
- `src/value.rs`: what the game makes of a text, and which values are allowed
- `src/texts.rs`: the translations, loose or in the archives in Data, in the language that `Skyrim.ini` has, else in English
- `src/menus.rs`: the menus, where a setting is kept, and saving
- `src/plugins.rs`: the INI and TOML files of SKSE plugins, and what kind of setting a value is
- `src/letters.rs`: files in other letters than UTF-8
- `src/presets.rs`: ready-made choices that a mod brings
- `src/keys.rs`: the keys of the game
- `src/chords.rs`: one key or several at once, in each form that files have for them, and the numbers of Windows for keys
- `src/comments.rs`: what the comments there say about a number
- `src/json.rs`: their JSON files
- `src/dmenu.rs`: the pages for dMenu
- `src/papyrus.rs`: compiled scripts (`.pex`)
- `src/machine.rs`: runs what a script does to show its menu, with made-up answers for all that only the game knows. Nothing else of it happens
- `src/scripts.rs`: finds the menus of SkyUI in the plugins, and reads them with these two

**Settings in the save.** Our part in the game, [settings/engine](settings/engine/README.md), writes what it saw there into `SKSE/Plugins/AtriumSettings.menus.txt`, and sets in every save what is in `AtriumSettings.txt` beside it.
`src/saves.rs` reads the first file and changes the second. In `list`, such a setting has the place `save`, `kept` says whether it is set in every save, `failed` why that did not work the last time, and `why` is there if only the game can change it.
`saves` says how it stands with the part in the game: `ready` if it can be added, `old` if a newer one is here, `on`.

`crashed` is a menu at which the game ended twice in a row. The part in the game leaves it out then, as `keep` does, until somebody turns it on again.

A menu that the game did not show yet is read from the scripts of its mod, and has the values of a new game (`unseen`). A value that only the game knows is null. A text that shows its next value with each press is a list.
The game says best what a menu has, so what it saw wins, and the scripts only add how it looks. Reading them takes most of the time, so `list` keeps the result as `atrium-menus.json` in `<first>`, and
reads again only after a plugin, a script or an archive has changed. A line without a name has the one of the line before it in its row or column. Another `<first>` for the same Data folder can have a copy of that file.

- `set` and `reset` change what is wanted in every save. `reset` goes back to the value before the first change, and that counts in every save too.
- `keep` leaves one setting as each save has it, a whole mod without a setting, or everything without a mod. What was wanted is still known.
- `take`: all settings of the next save that is loaded count in the others too.
- `forget` drops all that is wanted for a mod. `saves.gone` names those whose plugin is not in Data any more, with the number of their settings.
- `make` writes a mod with `AtriumSettings.dll`, if that is beside the program. The two files are in it, so that Atrium keeps them for each profile.

## plugins

A library without a program. It uses `flate2` for compressed records.

```rust
let game = atrium_plugins::Game::read(data_folder, plugins_txt)?;
for npc in game.adults() { /* race, sex, factions, outfit, … */ }
```

- `adults()` is the only way to get an NPC. Children, and everybody who may be one, are in `left_out()` with ID, name and reason. There is no setting.
- `sources(npc, Part::Traits)` gives the NPCs that race and sex really come from, if there is a template or a list.
- `race`, `outfit`, `armor` and `other` (faction, keyword, voice, class) find a record by its ID, `text_id` writes `0x800~Mod.esp`.
- `can_wear` says if a piece has a mesh for a race, and `meshes` gives the paths of these meshes for men or women. For a child race it gives none.
- `Plugin::damaged`, `broken` and `missing` say what could not be read. Show it to the user.
- `home` is the plugin that made a record, `plugins_of` all that have a record of an NPC.
- `archive::read(path, folder, wanted)` gives the files in a folder of a `.bsa`. It needs no `Game`, and without the folder it only reads the lists: 400 archives with 5,000 files each in 0.04 seconds on the Mac.
- `Game::read_everything` also knows spells, weapons and all other records, but not cells, worlds and dialogue. Only then `exists` is sure.
- Tests of other tools write their plugins with `plugins/tests/made_up/mod.rs`.

Files: `src/file.rs` the bytes, `src/order.rs` the load order, `src/record.rs` the fields, `src/children.rs` the rule about children,
`src/strings.rs` the names that the game keeps in other files or archives, `src/archive.rs` the files in a `.bsa`.

## clothing

```
cargo run -p atrium-clothing -- choices <Data folder> <plugins.txt>
cargo run -p atrium-clothing -- names   <Data folder> <plugins.txt>
cargo run -p atrium-clothing -- plan    <Data folder> <plugins.txt> <rules.json>
cargo run -p atrium-clothing -- write   <Data folder> <plugins.txt> <rules.json> <output folder>
cargo run -p atrium-clothing -- why     <Data folder> <plugins.txt> <NPC>
cargo run -p atrium-clothing -- check   <Data folder> <plugins.txt>
cargo run -p atrium-clothing -- picture <Data folder> <plugins.txt> <outfit or piece> ... <output folder>
cargo run -p atrium-clothing -- model   <Data folder> <plugins.txt> <men|women> <outfit or piece>
cargo run -p atrium-clothing -- played  <po3_SpellPerkItemDistributor.log>
```

All print JSON, for a page in Atrium. `names` is for the outfit builder: what the things of each mesh are in the game, by its path without `_0`, `_1` and `.nif`, such as `"meshes\\clothes\\chef\\m\\chef": {"name": "Chef's Tunic", "kind": ["Simple clothes", "Cook"], "for": "Only for cooks", "people": 5}`. `kind` and `for` are in the words of the window for NPC clothing, and not there if nothing says them. `people` counts who has it on or may by chance, with the rules of all mods and our own, each person once. `choices` lists what a rule can name: groups of people, mods with something to wear, outfits with their pieces, single pieces and weapons with their `place`, factions, races, NPCs, plugins. `plan` changes nothing
and says who gets what (`npcs`), who keeps what they have and why (`not`), how many of a group only change because the game makes them from others (`as_picked`), what is wrong with rules and plugins (`problems`), each piece of what they get (`looks`), and how many are left out as
children (`left_out`). `write` does the same and writes the files for SPID into the output folder, which becomes a mod. The rules, from top to bottom:

```json
{
  "rules": [
    {
      "name": "Bandits",
      "who": { "groups": ["Bandits"] },
      "outfits": ["Furs.esp", "MyFurOutfit", "0x800~Mod.esp"]
    },
    {
      "name": "Ysolda",
      "who": { "npcs": ["Ysolda"] },
      "outfits": ["FineClothesOutfit01"],
      "over_others": true
    },
    { "name": "Night", "sleep_outfits": ["MyNightOutfit"] },
    {
      "name": "Farmers",
      "who": { "classes": ["Farmer"] },
      "combine": ["Wardrobe.esp", "0x801~Boots.esp"]
    },
    {
      "name": "Half of the town",
      "who": { "factions": ["TownWhiterunFaction"] },
      "except": { "npcs": ["Nazeem"] },
      "chance": 50,
      "outfits": ["MonkOutfit"]
    },
    {
      "name": "Cloaks",
      "who": { "plugins": ["Skyrim.esm"] },
      "pieces": ["0x801~Cloaks.esp", "0x802~Cloaks.esp"]
    },
    {
      "name": "Guards",
      "who": { "groups": ["Guards"] },
      "except": { "own_look": true },
      "mods": ["*"],
      "kinds": ["heavy", "light"],
      "uniform": true
    }
  ],
  "clothes": { "Furs.esp": "light", "0x801~Mod.esp": null },
  "general": { "women": { "robes/mage": 10 }, "men": { "hats": 25 }, "others": true }
}
```

- `who` is the same as for `looks`. A name that is not there any more fits nobody, and the plan says so.
  `npcs` and `plugins` also count for random guards and bandits, if the game picks one of these for them.
- **`groups` are names for people that everybody knows**, such as "Guards", "Priests" or "Townspeople", so nobody has to look for factions. They are in `src/groups.rs`. New towns of mods belong to the townspeople if their faction is called like those of the game.
  `groups` in `choices` has those that are in this game, with the number of NPCs, each only in the first one that fits, what most of them wear now (`wears`), and who of those that clothes are made for is in it (`own`), so that a page can show first what suits them. The more special ones come first, and rules should stand in this order, because an innkeeper is also one of the townspeople. A rule for the townspeople alone also needs `"except": { "groups": [...] }` with those before them.
- **`outfits` and `sleep_outfits` can name a whole mod**: all its outfits that have something for the body. It has the same chance as one single outfit in the list, or a mod with 300 of them would win nearly always.
  `mods` in `choices` says for each mod how many `outfits` and single `pieces` it has, if there is something for the body among the pieces (`has_body`), if men get nothing of it (`only_women`, also if all that men have there are meshes of the game itself), and how many people wear something of it already or may (`worn`), also because of the rules of others. With 0 there, a mod is installed but nobody ever wears its clothes. `unreadable` is there if the name of its file has special letters: SPID cannot read it, and Skyrim reads it differently in our plugin, so nobody gets its clothes.
  Mods in `also` beside `rules` count like those that nobody wears yet, so `"*"` takes them too. Never one with `not_for_adults` in `choices`: somebody who may be a child, or is very small, wears something of it.
  `idle` in `choices` has the files for SPID of other mods that dress nobody, because all outfits in them are not there. `needs` are the plugins with those outfits, if the file says which ones. The window shows them on the page Your mods, and Atrium adds `found`: the mod in the library that has each of these plugins, and if it is on.
- **`mods` with `kinds` lets the tool choose by itself.** `"*"` is all mods with clothes that nobody wears yet, so a new mod needs no new rule. Whoever a mod brings only to sell its clothes does not count, as long as most of them are on nobody: all who wear some of it are in the group of shopkeepers, and none can follow the player. The sets of the Creation Club count like those of mods. Its four relics, such as Lord's Mail, go to nobody by themselves, like all with the keyword `DaedricArtifact` or `VendorNoSale`. The first type in the list that the mods have counts. Without `kinds`, everybody stays with the type of clothes that they wear now, only from these mods. Outfits and single pieces both count, as with `outfits` and `combine`.
  `everyone` in `choices` has ready rules for all 19 groups. The window uses them for a group with a choice of its own.
- **A town and its hold can be named like a group.** `towns` in `choices` has the ten that the game has, by the factions of the town and of its hold, each with a ready `rule` and the number of people. It is about shopkeepers, innkeepers, bards, farmers, workers and all others who only live there. Guards, priests, jarls and so on stay with their own group, and the rule leaves them out. `town` of a person in `choices` and in the plan says it too.
  The rule belongs behind those for shopkeepers and for farmers, and before the one for the townspeople.
- **A type has up to three parts**: `light`, `light/elven`, `light/skimpy` or `light/skimpy/elven`. The categories are `heavy`, `light`, `strong` (armour like ebony or glass), `robes`, `fine`, `simple`, and `hats`, `cloaks`, `jewelry` and `extras` for what goes on top. `under` (underwear, swimwear and what is meant for the bed) never goes to anybody by itself.
  The styles of each, such as `nordic`, `mage` or `royal`, are in `src/types.rs`, with the words that they are known by. `types` in `choices` has them with their names. A type without a style takes all its plain styles, but never what is skimpy. `skimpy` alone is all that is skimpy.
- **How the tool sees the type:** armour by its weight class, and strong armour by its material or by how well it protects. All else by the keywords for rich and poor clothes, by words in the name (robe, noble, farmer ...), and by the price. Where fine clothes and strong armour begin is measured on the clothes of the game itself. The style is from the name, then from the EditorID and the name of the mod.
  `clothes` in `mods` of `choices` has all things by their type, with the `place` where they are worn and `for` whom they are made. `creatures` are made for something without a human shape: nobody gets them by themselves, but somebody can pick them. `unsorted` has those without a type, by the reason.
  Bodies, hair, tongues, tails and what a mod needs for its work are no clothes. They are in no list, and `left_out` says how many a mod has.
  `clothes` in the rules corrects a type for a whole mod or for one thing. `null` is for nobody. A mod for nobody gives nothing at all, also not what was picked for one person. What is said about a whole mod does not count for its underwear, hats and the like, but what is said about one thing always does.
- **`general` beside `rules` has the sliders**, how many of 100 women and men wear a type, for all whom no rule is about: `{ "women": { "light": 30, "skimpy": 10, "hats/hat": 20 }, "men": {}, "others": true, "keeps": ["Guards"] }`. The types for the body can be 100 together, and those on top 100 each.
  It is always the same people, and one more of 100 changes one or two of them. Who wears armour now is the first to get armour. A hat only goes where nothing is yet, and helmets and masks of armour only go with armour. Skimpy clothes, modern ones (jeans, hoodies, sneakers) and masks have to be asked for: `hats` never gives a mask, `hats/mask` does. With `others`, all others get new clothes of the type that they wear now. The groups and towns in `keeps` keep their clothes. A town there also gets nothing from the rules for shopkeepers, farmers and townspeople.
  `general` in the plan says how many people a slider is about (`people`, and `all` for what goes on top), and how many wear each type because of it (`types`). `wear` is what all of `people` have on in the end, whoever decided it. `nothing` says how many people of a race can wear nothing that the mods have for the body, such as Argonian men, if `others` is on. `lacks` says how many keep a type of clothes because the mods have none of it for them. `short` has the types that fewer people get than a slider asks for: `who` is for whom the mods have none, like `{ "farmers": 30 }`, and `now` is what these wear. All records of one person count once and get the same type.
- **What is made for somebody comes before the sliders.** Clothes named after a hold, an army, a race, a faction or a person (`Owners` in `src/kinds.rs`) only go to them by themselves, and they get them first. Guards and soldiers in the clothes of their group keep these if there are no new ones for them, and so does somebody whose clothes nobody else wears. A hat can still go on top. The guards of a hold wear what the hold has and not what an army has, although the game has them in both. Winterhold and Morthal have no faction for their guards, so there it is `GuardDialogueFaction` together with the crime faction of the hold. A job with a rank below zero counts too, because nearly all jarls, stewards and housecarls of the game have theirs like that. What only children or very small people wear in a mod is for nobody else, and neither is a mod that only has such people. What only one person wears who is from the same mod, such as a follower, stays theirs too, unless a rule names the mod. Whoever is not human by the name of the race, such as a hagraven, keeps the clothes of that kind, and mannequins are not in any list. Only a rule that names an outfit or pieces can change a creature.
- **If no mod has a type, a slider gives clothes of the game itself**, but only what at least three people with different names wear there. Of things that look the same it takes the one without magic that most wear, and only shoes and gloves come with it, no rings or crowns. Whoever has clothes of that type on already counts first and keeps them. `common` in `mods` of `choices` says how many of each type there are for that.
- **People wear one set.** With clothes that the tool chose come the shoes, gloves and helmet of the same mod and name. Only simple clothes and what goes on top are mixed.
- `who` and `except` also have `wears` (kinds that somebody wears now) and `own_look` (somebody with a name whose clothes nobody else wears, such as a general or a jester, or who has none that the tool can see).
- **What somebody picks by hand is worn together.** A single piece in `outfits` that is not for the body, such as a cloak or a hat, is not one more outfit to choose from: it goes over the others in the list, and everybody of the rule gets it.
  Of two cloaks each gets one. If only a cloak is in the list, it goes over the clothes that people have now. Whom it does not fit gets the outfit without it. Its colour goes with the clothes below it. Not with `mods` in the same rule: then the pieces only go with other pieces.
- **A rule with an outfit that is only about `npcs` comes before all others**, wherever it is in the list, so one person gets exactly what was chosen for them. `outfits` also takes a single piece for the body, and then the person gets shoes of the same mod with it, those with the most alike name. `woman` in the plan says which picture fits, and `group` the first of the groups that they are in, whatever rule they have, so that a page still finds them there. If its mod is gone, the person gets what the other rules give. `gone` in the plan names each plugin that is not there (`needs`) and the `rules` that wait for it, and Atrium adds `found` as for `idle`. Whoever is not surely an adult is refused, also by ID.
- **Each person has tags:** what they do (`cook`, `smith`, `mage` ...), their `standing` (`ruler`, `rich`, `poor`), what they are if they are not like other people (`being`, such as `ghost` or `dremora`), their `role` (`follower`, `leader`, `family` of a ruler), their `place` (ten towns, and `cold` for the snow), where they are from, how they fight, and `old`. `tags` of a person in `choices` has them, `types.tags` has all that there are with their names, and `why` says the reason of each. Most people are `common`, so no list says it, but a rule can still name it. `src/tags.rs` finds them from factions, names, outfits, classes, voices, routines, relations and homes. If there is only a hint, the reason starts with "probably". Whoever has a tag of `being` keeps their clothes, unless a rule names them or the tag. Records that are nobody, such as those for tests, are in no list. Only the strongest sign that somebody has counts. What others have too is no sign: the robes of a monk do not make a priest, nor does the class of a mage make one of somebody in the clothes of a farmer. Commanders and the court of Volkihar are `rich`.
  `who` and `except` also have `tags`, as in `"tags": ["cook"]`. Of several kinds one of each must fit: `guard`, `soldier` and `nord` are guards and soldiers who are Nords. `SETS` in `src/tags.rs` has groups such as `fighters`, for all tools. `tests/known_people.rs` compares 171 people of the game with what is known of them. It needs the folder Data in `ATRIUM_TEST_DATA` and does nothing without it.
- **Clothes of a work are only for those who do it.** The table in `src/suits.rs` says which style is for whom, and `for` of a style in `types` says it in words, such as "Only for cooks". Whoever finds nothing that suits them keeps their clothes. What somebody picks by hand, and a style that a rule or a slider names, is given all the same.
  Fine clothes without a style, such as those for a party, are for people who are well off, who have no work, or whose main work is in a shop, an inn, a temple or the like. Hard workers, servants, cooks, fighters, outlaws, people who are outdoors a lot, and those who have little get them only from a rule that asks for fine clothes. A share of the sliders is a wish and does not count more than this.
  Clothes of somebody's own work come before the shares: a cook gets clothes for cooks if a mod has some, and not skimpy ones of another kind.
- **What a mod made only for women stays with women.** Some mods name a mesh of their own for women and one of the game for men, so a man would stand there in plain studded leather. Such a piece counts as one without a mesh for men, in all kinds of rules. This is not so for the files of the game itself, and for mods that only change how something of the game looks. Boots of the game in an outfit with a body for men are fine.
- `except` has the same lists as `who`. Whoever fits one of them is left out, also if that is only possible and not sure.
- `chance` from 1 to 100 is how many of 100 the rule is about. It is always the same ones as long as the rule keeps its name, and the others get what a later rule gives.
- `"people": { "never": ["0x1A696~Skyrim.esm"], "followers": true }` beside `rules`, the same as for NPC looks: whom `never` names keeps their clothes, whatever else is set.
  `"tags": { "0x1A696~Skyrim.esm": { "work": "cook", "standing": "rich" } }` in it is what the user knows better about somebody. Without one of the two words it is as the tool finds, and `"work": "none"` is for somebody without special work.
  It counts for single records. Whoever has several, such as one for a battle, has the others as `other_records` in the plan.
- `"turns": { "0x1A696~Skyrim.esm": 1 }` beside `rules` gives one person the next of what the rule has for them, 2 the one after that, and after the last one it starts again. Nobody else changes. `more` of a person in the plan says if there is something else. A uniform is not for one alone.
- `changes` in the plan has everybody who gets something else than from our files that are in Data now, with the name of the outfit that they had from those. Without such files it is not there.
- **Followers get nothing**, unless `people` has `"followers": true`. SPID puts on what it gave at each start of the game, so they would take off the gear that the player gave them. That is everybody who can follow the player, also those who only can after a quest.
  For all others the lines have SPID's own filter `-T`, so whoever becomes a follower in the game loses our clothes at the next start.
- **`uniform`** is for guards and soldiers: those who wear the same on the body now get the same, and all of one army too. As long as there are enough clothes that fit, no two uniforms are the same. The two armies never look alike, and if there is only one new armour, one of them keeps its own. Many mods have armour only for women: if there is some that the men of a hold can wear too, all of them get that.
- **Bandits do not all look the same.** The game makes many people from one NPC, and SPID gives all of them the same outfit. With SPID 7.3 or newer, a rule spreads up to six other outfits of its own among people who are not unique:
  each has a chance of 15 in 100, and the first one that hits counts. SPID's dice always fall the same way for the same person in a save. `or` in the plan names them, and `gets` is for all who have no luck with the dice. Not for uniforms. An outfit that keeps what somebody had on before is never given to others.
  There are at most 60 such lines, because SPID looks at each one for everybody whom the game loads, and writes it into its log.
- **A crowd keeps its clothes after the next save.** The dice of SPID go by the text of the whole line **[S]**, so one more name in it gives everybody in it something else. The tool reads the lines of its files that are in Data now, keeps each one that still holds letter by letter, and only adds lines for those who lack more than half of their outfits.
  It starts anew if the old lines serve less than two thirds of what new ones would. A line holds if all in it can still have the outfit and it reaches nobody else.
- **What fits the body comes first.** The outfit builder writes down which meshes only have files for another body, and which have none (`Atrium outfits.json` in Data). A rule with `mods` first takes what is in neither list, then what does not follow the shape of the body, and last what is for another body.
  A rule that names an outfit or pieces gives them anyway. `problems` says how many people get clothes for another body. Without that file nothing changes. A uniform stays the same for all, also if it does not fit some of them well.
- **`"covered": true` beside `rules` is for who wants no revealing clothes.** A rule with `mods` then only takes clothes that cover more of the body than they leave bare. The tool measures that on the mesh, for men and for women, from the front. Where the game takes one of several coats, the barest counts. It makes no picture of it.
  Shoes, hats and gloves do not count, but nobody gets those of a mod whose clothes were all left out for them. What the tool cannot see, because the mesh is damaged or for below clothes, is left out too. A rule that names an outfit gives it anyway. Without the switch nothing is measured.
  `bare` in the plan has what stays away because of that, each with `id`, `name`, and if it is too little on `men` or on `women`. If that is wrong for one of them, say in `clothes` what it is, such as `"0x801~Mod.esp": "light"`: then it counts as good enough. A word about a whole mod does not do that.
- **`"sold": true` beside `rules` lets merchants sell what people wear.** `write` then also makes `SKSE/Plugins/SkyPatcher/container/Atrium clothing.ini`, with one line for each kind of chest that a shop has: up to 20 pieces, the same ones each time. A shop only gets what it deals in, by the keywords in its own list, since the game hides everything else. A mage gets robes and no other clothes.
  Nothing of the game itself, no underwear, and nothing that is made for a faction or one person, such as the armor of guards. `shops` in the plan says how many shops get something. It needs SkyPatcher, which adds the goods at each start and changes no save **[S]**. When a chest that was open before gets them is up to the game **[?]**.
- **Nobody gets what has no mesh.** If the file is neither in Data nor in an archive there, the person would be partly invisible. `problems` names the mod. Without the archives of the game in Data, or if one cannot be read, nothing is called missing.
- `problems` names a version of SPID that is known to dress people badly, if somebody gets something.
- `problems` also names each rule that nobody fits, and each that never has a turn because of the rules before it.
- A rule gives `outfits`, `sleep_outfits` for the night, `pieces`, or several of them. An NPC gets one from each list, and always the same one. `what` in the plan says which: `outfit`, `sleep` or `piece`.
- For outfits the first rule that fits an NPC counts, and for the night too. **Pieces come from every rule that fits**, so one rule can give a cloak and the next a ring.
- A piece is only given where there is room: not over a piece of the outfit, of our other rules or of other mods, and only if it is made for the race. If that depends on chance, `unless` says so.
  Nobody gets a thing that they carry already. If they carry something else for the same place, `unless` says so. Whether they put a piece on is up to the game **[?]**.
- **`combine` is for mods that only bring single pieces.** It takes whole plugins or single pieces, and each NPC gets an outfit made of them: one piece for the body, and then something for the other places, never two for the same one.
  Shoes, skirts, trousers and what is under them always come if there are some, of all else (hats, gloves, cloaks, jewellery) half of the people have nothing. The same NPC always gets the same, and a rule has up to 100 different outfits.
  If nothing in the list is for the body, the NPC keeps its own clothes, and the new pieces replace what it has in the same places. So this is also the sure way to a cloak: as part of the outfit, not as an extra piece.
  Heavy shoes go with heavy armour and cloth with cloth, if there is a choice. **Strong colours do not clash:** to a red dress come red shoes and no green hat. Grey, black, white, brown and leather go with everything. The tool sees the colour in the texture. Of a whole plugin it takes no shields, and of pieces that look the same only one, best without magic. `gets` names the pieces, and has their IDs as `pieces`.
- For `combine`, `write` also makes the light plugin `Atrium clothing.esp`. It only has outfits and changes nothing of others. If a mod has an outfit with exactly these pieces, people get that one, and there is no copy of it here. `plugin` in the plan says how many (`outfits`) and which plugins it `needs`.
  **It has to be active, and to load after these. If one of them is removed, write the files again before the next start, or the game does not start.** Without a rule that needs it, `write` removes it from the output folder.
  An outfit with the same pieces keeps its ID, so a save goes on. There is room for 2048 outfits. If that is not enough, the tool makes fewer different ones. Their pieces can come from 250 plugins. That is only a limit if hundreds of mods bring NPCs who keep their own clothes, and `problems` says so.
- A man gets no piece that only has a mesh for women, and no outfit that would leave a hole there. The other way round the game takes the mesh for men.
- With a bow come 20 iron arrows, with a crossbow 20 steel bolts.
- **Warm clothes in the snow.** In Windhelm, Winterhold, Dawnstar and at the Skaal, whatever the tool chooses is rather warm. The game marks that itself, with the keywords `Survival_ArmorWarm` and `Survival_ArmorCold`, and many mods do too. For all others, words such as fur, wool, cloak or scarf tell it. With fewer than four warm ones of a kind, a town would look the same, so then people only avoid what is marked as cold. A uniform needs one. What a rule names itself stays as it is.
- **Chiefs and leaders are better dressed.** Somebody whose name has a word such as chief, captain, boss or leader gets one from the best third of what fits them, by protection and then by price, and never fewer than two to choose from. That is only for what the tool chooses itself: a uniform, and what a rule names, stays as it is (`src/leaders.rs`).
- **Shields and weapons stay.** New clothes take the place of the whole outfit, and the outfits of guards have their shield in it. So whoever had a shield or a weapon there gets it as an extra thing (`keeps`), unless the new clothes, another rule or their pockets have one. If it is not sure that they had it, they do not get it.
- NPCs that wear the outfit anyway have no line, unless the rule has `over_others`.
- NPCs that get an outfit from another mod by SPID or SkyPatcher keep it, unless the rule has `over_others`, or gives `outfits` and names only people, or that outfit is empty and would leave them with nothing on. Whoever chose an outfit for one person wants to see it. `unless` names lines of others that may win, by chance or in some places, only the first of each file ("and 12 more").
  `chance` is in how many of 100 cases the NPC gets the outfit at most, if other mods roll dice before. `problems` names a rule if that is below 50 for some of its NPCs. Pieces come in addition, so for them `over_others` changes nothing.
  If SkyPatcher changes one that the game may pick for a random guard, the guard has no line of their own.
  Files for SkyPatcher only count if it is installed, since many mods bring some for those who have it.
- SPID takes the first line that fits, in the order of the file names. So there are two files: `!Atrium clothing_DISTR.ini` wins over others, `~Atrium clothing_DISTR.ini` does not.
- The files name each NPC by ID, never a faction or a race. Children have no line, and are kept out by ID if they are made from an adult who has one. There is no setting for it.
  Before writing, the text is read again, and nothing is written if a child could be reached.
- Write the files again when the mods have changed.

`why` answers "why does Lydia wear that?" for one NPC, by name, EditorID or ID, with all files as they are installed, also ours. If several have the name, it answers for each.
`day` and `night` are lists of `gives`, `place` (file and line) and `sure`. The first one that is sure counts, and those before it win by chance (`chance`, of 100) or in some places. `pieces` add up.
"the NPC itself" is what the plugins say. Children are not answered for.

**`--over <file>`** goes with `choices`, `why`, `plan` and `write`. It names files that count although they are not deployed yet, such as the meshes that the outfit builder has just made. That is true for all that the program reads. Each line has the path in Data, a tab, and where the file is, or nothing if it will be gone.
Which plugins are active only says `plugins.txt`. A line without a tab is refused, or half a list would give a wrong result that nobody notices.

**`--tags <file>`** goes with `choices` and `why`, which have no rules. It has the same as `people.tags` in the rules.

**`--colours <file>`** names a file where the program keeps the colours of clothes that it combines, and how much of a body clothes cover, so that it reads their files only once. Atrium has it beside the pictures. It can be deleted at any time.

`check` looks at the files of SPID, KID, Base Object Swapper, AnimObject Swapper, Crafting Recipe Distributor and SkyPatcher, and changes nothing. `files` is how many there are, `faults` those with something to say:

- `unread`: why nothing of the file is read. The program is not installed, the file is in the wrong folder for its version, or its name is spelled wrong.
- `missing`: plugins that are not active, and how many lines name them. Show it as a note, not as a fault. Many files are made for several mods.
- `wrong`: `line` and `why`. An ID or a name that is not there, a word that the program does not know, too many parts, a line below a heading where SPID and KID stop, or one for SPID that gives the wrong kind of thing, or an outfit with nothing in it, which leaves people without clothes.

It does not see if an ID in the world is there (cells, and what stands in them).

Old files of KID, Base Object Swapper, AnimObject Swapper and Crafting Recipe Distributor that the installed version only reads in a folder of its own need no tool: Atrium puts them there with each deploy.

`played` says what the clothes did when Skyrim ran last, from the log of SPID, like `played` of `looks`: `people` is how many different people came near and got something from the list, `such_as` has up to three names, `problems` what to repair, and `notes` why it is nobody.
`naked` has the names of those who stood there with nothing on because an outfit is empty, by the file for SPID that gave it, and `refused` those who kept their clothes because an outfit is not made for their race. The log does not say who is a child, so Atrium only shows names that it knows as adults.
SPID writes this down since 7.2 **[S]**. For an older one, or one that is set to write only faults, a note says so. The words are from the source code of SPID 6.8.2 to 7.3.3, and lines of real logs in its public issues look the same.

Files: `src/person.rs` an NPC after its templates and lists, `src/spid.rs` and `src/skypatcher.rs` the files of the two engines, `src/rules.rs` who gets what,
`src/groups.rs` the names for groups of people, `src/types.rs` all types with the words for them, `src/kinds.rs` which one something is and for whom, `src/everyone.rs` the ready rules for groups, `src/general.rs` the sliders, `src/shops.rs` what merchants sell (whose chest it is comes from `plugins/src/shops.rs`), `src/choices.rs` what a rule can name,
`src/combine.rs` the outfits made of single pieces (the plugin for them is written by `plugins/src/made.rs`), `src/colours.rs` which colours clash,
`src/tags.rs` what people are, `src/suits.rs` which clothes are for whom, `src/why.rs` why an NPC wears something, `src/check.rs` the rules that do nothing, `src/covers.rs` how much clothes cover, `src/warm.rs` warm clothes in the snow, `src/leaders.rs` who gets the best, `src/played.rs` what the last game did.

`picture` draws clothes into small PNG files: 256 x 256, in their colours, seen from the front and a little turned, on a clear background. A thing is an outfit or a piece by its ID, or pieces with a `|` in between, like `0x1~A.esp|0x2~A.esp`. Instead of them, `@<file>` names a file with one in each line, since a command cannot be as long as one likes.
The answer has the names of the files for `men` and `women`, the same one if both wear the same mesh, or `why` there is none. The meshes come from Data, from `--over`, and from the archives. It reads those of the Special Edition and those of the older Skyrim.

- **Never a body.** Each part of a mesh with the look of skin is left out: the kind of its shader, its textures, and its name if these two say nothing. If nothing is left, there is no picture.
- All clothes have one, also underwear, swimwear and what is for the night, **always as the empty garment, as in a shop**. A mesh with nothing but skin has none. In clothes that leave much bare, a part that is called like one of the body is left out too, unless it is called "Body" and is too small for one.
- **None at all** of what is no clothing: toys, piercings and other things for intimate parts, by all names of the piece and its meshes, and parts of a body, which have no name in the game. Nothing for children is drawn, and no mesh for a race of children is read.
- **Colours** come from the texture of each part, or from the one that the plugin gives it instead, since many mods only bring other colours for the clothes of the game. A part without its texture is light grey. They are made lighter than in the file, because the game has stronger lights.
- The name of a file comes from the meshes in it (path, size, date) and from what the plugin changes. Its textures stand in a note inside the file. So one that is there and still right is not drawn again, and one with a new texture is drawn again under the same name. A new version of the drawing makes new names.
- A damaged or far too large mesh gives no picture, a damaged texture gives grey, and both do no harm.
- **A mesh by its path** in Data is a thing too, like `meshes\armor\knights\BlackBoots`, for clothes that BodySlide builds. Without its ending it is the one with `_1.nif`, or else with `.nif`. It has the textures that it names itself, and men and women get the same.
  `<what it makes>><mesh in ShapeData>` is a version before BodySlide builds it. All rules above count for what stands before the last `>` too, and no other folder is read.

`model` prints the shapes and the textures of one thing, to show it in 3D, with the same limits as `picture`, or `why` there is none. `points` and `normals` have three numbers of four bytes for each point, `places` two (where it is on the texture), and `triangles` three numbers of two bytes each, all as base64 with the lowest byte first. `texture` is the place in `textures`, PNG files with at most 512 pixels on a side. What is not more solid than `hole`, of 255, is not seen. More than 400,000 points are too many.

Files: `src/picture.rs` which meshes and textures belong to a thing, `src/model.rs` the same for 3D, `src/mesh.rs` the shapes in a mesh, `src/texture.rs` the colours of a texture, `src/draw.rs` the drawing. The layout of meshes is from the public description of the NifTools project (nif.xml), that of textures from the one of Microsoft, and the code is our own.

## looks

```
cargo run -p atrium-looks -- check <Data folder> [--skin "<name of the mod with the skin>"]
```

It changes nothing. It ends with 2 if something is certainly wrong. Guesses are listed apart.

```
cargo run -p atrium-looks -- choices <Data folder> [<plugins.txt>]
```

It prints JSON for a page: all presets, skins and paints that a rule can name. `fits` says, by the names, whether a preset, skin or paint is for the body that is installed. A preset also has `size`: how much more room it takes than the body as it is built now, in percent, or less if below zero. Without a body whose morphs can be read there is none. A paint also has `sexes`, both if its names say nothing, and `texture` for its picture. `file` is the one in the Data folder that it is from, or the archive. A skin also has `colour`, like `#e2b59e`: the middle colour of its face, else of its hands or its body, for the first of its `sexes`, as light as it is in the game. Without a texture that can be read there is none. With the list of plugins it also has `groups`, with the number of people in each, who only count in the first one that fits, in the order in which their rules should stand.

Each of them also says what it is:

- `kind` is its type, from the main one to the smallest, such as `athletic/muscular`, `light`, `tattoos/back/dragons` or `makeup/lips`. `kinds` has all types there are, in the order of a page, and `names` for the user in it. This is the only place with these names. `other` means that nothing says what it is. For a tattoo only its place can be unknown: `tattoos/body`.
- `tags` are what it is besides, for shapes `small`, `medium-size` or `large`, as measured.
- `megabytes` of a skin is how large its files are, about what the graphics card needs for it. `write` has a note if the skins that people get are 2 GB or more. Files in an archive do not count.
- For a man, a broad chest above a narrow waist is athletic, where the same numbers for a woman are curvy.
- `by` says what decided it, so that a wrong one can be found: its name, its file, its folder, its sliders, its size, its colour, its place in RaceMenu, or the drawing. For a shape the name counts first, then the sliders for muscles, then the body as measured with the shape. For a tattoo the name says more than the place in RaceMenu, and if both say only "body", the drawing is compared with the surface of the body.
- `sexes` of a paint are for whom it is, and `sexes_by` what says so. In this order: what the user says, its name and path, the name of its mod, a word that only fits one (womb, beard), and last its type: pubic hair, makeup and nails are for women, hair on chest and belly is for men. `kinds.usual` has these types. Without a sign it is for both, and a mod that names bodies of both is too.
- Body hair is `body-hair/pubic`, `body-hair/chest-and-belly` or `body-hair/other`, and `body-hair` still means all of it.
- `made_for` is the race, the group or the person that a mod made it for, by its name. `kinds.made_for` has all but the persons.
- `out` says why nobody should have it: it is only for tests, for clothes or for creatures, has no shape, has nothing on it, or is a part of a set that is there as a whole.
- `label` is the name of a paint without the marks of its pack.

```
cargo run -p atrium-looks -- picture <Data folder> <file> <output folder>
```

It draws tattoos into small PNG files, 256 x 256: only the part of the texture with something on it, on a plain ground and **never on a body**. The file has one texture on each line, as `texture` in `choices` names it. The answer has one `{ "texture", "file" }` for each, or `why` there is none. Whatever is named after children never gets a picture, and everything else does, hair and private ones too, as the drawing alone. A picture is only drawn again if its texture is new.

```
cargo run -p atrium-looks -- figures <Data folder> <shapes.json>
```

It says what shapes look like on the installed body, in the order of the file, which has a list of `{ "name", "sex", "file" }` as `choices` names them. `weight` beside them is how heavy somebody is, from 0 to 100, and the body is as the game makes it for them; without it they are heavy, as BodySlide shows a preset. Each has a `picture`: the body as the sliders make it, with the hands, the feet and the head that are installed, in one grey, without its skin and **always in plain underwear**. The program takes the body out below that and puts a smooth cloth there, so the details of a mesh are in no picture and in nothing that this prints. The cloth follows the outline of the body, a quarter of a unit thick, and everything else is exactly the mesh. `src/figure.rs` does that, and there is no other way out. It is base64 of two bytes for each dot of 160 x 280, how solid it is and how light, and after a 0 comes how many dots are empty. `figure` instead of `figures` gives a `model` for a window that turns it: points, normals and triangles. A normal is as long as light gets there. A part that does not fit to the body is left out, and its place is closed.

A body that this cannot cover has a `form` instead, for a plain dummy as in a shop: the outline of the trunk, of the right leg and of the right arm, every 2.5 % of the height from the top, as cloth would lie around it. Each has its height, its middle from left to right and from back to front, and how far it goes from there to 16 sides, in thousandths of the height of the body. Without a trunk, legs or arms there is neither.

```
cargo run -p atrium-looks -- played <AtriumLooks.log>
```

It says as JSON what the part in the game did when Skyrim ran last: `people` is how many different people came near and had a look, `such_as` names up to three of them, `met` names all of them with what they had, the last one first, `problems` is what the user can repair, such as "Nobody got a look: RaceMenu is not there.", and `notes` what is so on purpose. The log is `AtriumLooks.log` in `Documents\My Games\Skyrim Special Edition\SKSE`, and each start of the game begins a new one.

```
cargo run -p atrium-looks -- why <Data folder> <plugins.txt> <rules.json or --everybody> <NPC> [--json]
```

It says in words what one NPC gets and by which rule, or why nothing. With `--json` it is a list, as `npcs` of `write`, since several can have the name. `weight` is how heavy the game makes them, from 0 to 100. Whoever is not surely an adult is refused. The NPC can be the name that the game shows, an EditorID, or like `0x1A696~Skyrim.esm`. It writes nothing.

```
cargo run -p atrium-looks -- write <Data folder> <plugins.txt> <rules.json or --everybody> <output folder> [--json]
```

It writes the list for our own engine, one file for OBody NG (5.2.0 or newer) and one for OSkin NG into the output folder, which becomes a mod. Without OBody NG in Data, its file only says who must never get a shape.
With `--everybody` no rules are needed: each adult gets one of the presets and skins that fit. It also names the clothing that cannot follow a new shape. What SPID and SkyPatcher give counts too, from other mods and from the tool for NPC clothing, so install its files first.
The engine is `AtriumLooks.dll`, built by GitHub on Windows. **If it is beside `atrium-looks`, it goes into the output folder too**, else it belongs in `SKSE\Plugins`. It needs RaceMenu, and neither of the two others.
Without the output folder everybody looks as before, also in a save that was made with it. Only who had a tattoo keeps empty places for it there, which nobody sees and the game still draws. For a save without them, turn off the tattoos first, load it and save again, and then turn off the rest.
With `--json` it says the same for a page: `rules` with their numbers of people, `needs` (mods without which nothing happens), `problems` (with `is_hint` if the looks work without it too), `notes`, `left_out`, and `npcs` with what each adult gets and why, and the first `group` that they are in, if there is one. If the game chooses one of several shapes, `example` is one of them, by the same dice and as often as in the game.
For somebody who is in the game once, it names exactly the shape, the skin and the paints that the engine will choose. Where the engine gives no paints, on Skyrim 1.7 and before 1.6.1170, it names none, and the list keeps them for later. For a guard or a bandit it says "one of", since the game has many of them. So it does if AutoBody AE or OSkin NG chooses. OBody NG gets the shape of each such person by name, so it gives them the one that is shown. Only where the settings of another mod name several does it choose by itself.
A problem that another tool can repair has `open`: the `kind` of that tool, and `at`, the place in it. That is the outfit builder for clothing without morphs and for a body that was built with a shape in it, which every other shape would come on top of, and the settings saver for a setting of RaceMenu that turns off shapes or paints.

**`--skins <file>`** goes with `choices`, `why` and `write --json`. Most skin mods write over the same files, so the Data folder only has those of one of them. This list names the files of each mod, and then every mod with a whole skin is one that a rule can name. How a line looks, and what counts as whole, is in section 10 of [LINKS.md](LINKS.md).
`write` then has `files`: what the output still needs, with `to` and `from`. The program does not copy them, since they are large.

**`--mods <file>`** goes with the same three and names the mod of each file, since often only that says for whom a tattoo is. Section 10 of [LINKS.md](LINKS.md) says how.

**`--over <file>`** goes with all four commands. It names files that count although they are not deployed yet, in the same form as for NPC clothing above. Only the slider sets of a new body count after its deploy, so its shapes can look a little different before.

The rules, from top to bottom:

```json
{
  "rules": [
    { "name": "Guards", "who": { "sex": "female", "groups": ["Guards"] }, "presets": ["Strong"] },
    {
      "name": "Women",
      "who": { "sex": "female" },
      "presets": ["Slim", "Curvy"],
      "skins": ["Fair Skin"]
    },
    {
      "name": "Tattoos",
      "who": { "sex": "female" },
      "paints": ["Vines*", "Rose"],
      "chance": 30,
      "color": "#7A1F1F"
    }
  ]
}
```

- `groups` are the names for people that everybody knows, the same as for `clothing`, and here also ten races, such as "Orcs", with their vampires, and "Old people". Nothing goes by race by itself. In `choices` the races stand last, with `is_race`, and so should their rules: a guard who is an orc gets what guards get. In `npcs` of the answer, `race` names it. A wrong name is refused, with a list of the right ones.
- `who` can also have `tags` (such as `cook`, see below; of several kinds one of each must fit, so `guard`, `soldier` and `nord` are guards and soldiers who are Nords), `sex`, `races`, `classes`, `factions` and `keywords` (EditorIDs), `plugins`, and `npcs` (EditorID or `0x1A696~Skyrim.esm`). An NPC must fit each list that is there.
- `except` has the same lists as `who`. Whoever fits one of them is left out, also if that is only possible and not sure, and gets what a later rule gives.
- `presets` are those of BodySlide, `skins` the packs and mixes for OSkin NG, which does not have to be installed. Each NPC gets one of them.
- Vampires only get a skin that also has their head, or none at all. Else the neck would show.
- `"stay": true` instead of all that a rule can give: the people of this rule stay as they are, also by the settings for other mods and with `everybody`. What a rule before it gives them stays.
- `paints` are body paints and tattoos for RaceMenu and SlaveTats. They are found in the mods. One for women is never for a man, and the other way round, also if a rule names it (see `sexes`). `*` takes all that are for the body that is installed. `chance` is in percent, and `color` is optional. Every rule that fits can give one. Only our own engine can do this. If nobody gets any in this version of the game, `no_paints` in `choices` says why.
- A name can end with `*`, and `*` alone means all that fit the body. In `presets`, `*women` and `*men` are all for one sex, so that a rule can be about both: `["*women", "Tall"]`. Shapes of mods that come later count too.
- A type can stand behind the star: `*/athletic`, `*women/slim`, `*/tattoos/dragons` for those on all places, or a tag, `*/large`. New mods count too. A star, with or without a type, never means what is made for others, or what has `out`.
- Children, and all who may be children, are kept out in all files, and once more in the engine. There is no setting for it.
- `"everybody": true` beside `rules` gives a preset and a skin that fit to all who have nothing by the rules and by the settings for other mods. Old people only get a skin, as with OBody NG and OSkin NG. With `"old": true` they get a shape too.
- What a mod made for one race, group or person (`made_for`) goes to them by itself with `everybody`, before everything by chance and after all rules, and to nobody else. Tattoos only if their type has a number in `shares`. A rule can still give it to others, and then the answer has a warning.
- `"shares": { "women": { "presets": { "slim": 25 }, "skins": {}, "paints": { "tattoos": 30, "tattoos/arms": 10 } }, "men": {} }` says how many of 100 of those with `everybody` get which type. For shapes and skins, types without a number share the rest, as much for each look, and if all have one and it is less than 100, the others keep what they have. A smaller type is a part of the larger one. Paints without a number are for nobody, and somebody can have one of each main type. Types that are not there do not count.
- `"start": "natural"` or `"bold"` in `shares` stands for ready numbers for shapes, in place of `presets` there. They go by the shapes that the mods bring: average ones, and those without a type, have the rest, and without these two the largest type has it. So nobody goes without a shape when a mod is gone, and a new one counts at once.
- **What is by chance goes by what people are**, unless `"work": false` is beside `everybody`. Each person has tags, the same as in NPC clothing (`clothing/src/tags.rs`): `tags` of a person in the answer, and all that there are in `kinds.tags` of `choices`.
  Shapes only lean to one side, and each stays possible: guards, soldiers, smiths, miners and whoever wears heavy armor are athletic more often, thieves and hunters slim or athletic, mages, scholars and priests slim or average, poor people slim, and rich people, cooks, innkeepers and merchants average, curvy or heavy. Armor counts first, then the main work, how somebody fights, and how they live. A type with 0 stays at 0, and nothing goes by race.
  War paint and Nordic and tribal tattoos are only for those who fight, and scars, dirt and skins with such a name only for them and for those who work hard or are poor. Rulers, rich people and priests have none of these. Whoever finds nothing that suits them keeps what they have. What the user or a mod chose for somebody comes before all of this.
  Ghosts, Dremora and others with a tag of `being` get nothing by chance, and nothing by a rule that does not name them in `npcs`, `races` or `tags`. Records that are nobody, such as those for tests, are in no list.
- With AutoBody AE, no choice of a shape counts, since that mod reads nothing from here. With OSkin NG, that mod chooses, and the numbers do not count. With OBody NG they count for everybody who is in the game once, and not for guards or bandits. The answer says so.
- `"types": { "presets": { "Slim": { "kind": "curvy", "for": "Orcs" } }, "skins": {}, "paints": {}, "files": { "textures/pack.dds": { "kind": "scars/back" } } }` is what the user knows better, for one look by its name, or for all from one file, as `file` in `choices` says it. The look counts more than the file. Without `for` it is as the program says, and an empty one means everyone. It stays if the mod changes. A type also brings back what has `out`, but not what is for creatures.
- Whoever has a body of their own without morphs, as many followers from mods have, stays as they are. A rule that names them in `npcs` still counts.
- `"without": { "presets": ["Huge"], "skins": [], "paints": [] }` beside `rules` names what nobody gets by chance: not with `everybody`, and not by a name with a `*`. A rule that says the whole name still gives it. OBody NG and OSkin NG get the same list.
- Two people with one shape by chance or by a rule for a group still differ a little: in the game each of them has it as if they were up to 15 of 100 slimmer or heavier than they are, always the same for each of them. Sliders that the body itself uses for the weight, often at the neck, the wrists and the ankles, go by the real weight, so nothing opens there. A preset with the same values for slim and heavy looks the same on everybody. Who has a rule of their own gets exactly that shape.
- `"again": { "0x1A696~Skyrim.esm": 1 }` beside `rules` gives this one person another look by chance than they had, and a 2 the next one after that. It is another shape if there are several, or else another skin, and their tattoos and their height by chance change too. Only for people who are there once. In `npcs` of the answer, `is_rolled` says for whom it does something.
- `"heights": 4` beside `rules` makes each adult up to 4 percent smaller or taller, always the same for each of them. It can be 1 to 10, and `true` from older lists is 4. Only whom the rules can be about, so not who shall stay as they are, and never your own character. Only our own engine can do this.
- `"player": "Slim"` beside `rules` gives your own character this preset, if the sex fits. Without it the character has the plain body. It is only the shape, never for a child race, and with OBody NG or AutoBody AE their menu is used instead.
- Files of the user and of other mods are only read. Settings for OBody NG and OSkin NG that are there count for our own engine too: those for single NPCs before these rules, those for groups after them. All for skins come after them, except what was changed in the menu of OSkin NG: our file there is `~Atrium looks.json`, since the last name counts first. Whoever stays as they are is named in both files, or they would get something by chance.
- `"people": { "never": ["0x1A696~Skyrim.esm"], "followers": true }` beside `rules`: whom `never` names stays as they are, whatever else is set. **Without `followers` only a rule that names them in `npcs` is about somebody who can follow the player.** `tags` in it is what the user knows better about somebody, as for NPC clothing.
- Whoever has the body UBE stays as they are too.
- Who has a shape from RaceMenu by the files of a mod (BodyGen) keeps it.
- Write the files again when the mods have changed.

- `src/nif.rs`: what a mesh and a file with morphs say about themselves
- `src/archives.rs`: the names in the archives of the game and of mods
- `src/check.rs`: the comparison
- `src/rules.rs`: the rules, and whom they fit
- `src/kinds.rs`: all types with their names, and the words, sliders and colours that decide them
- `src/drawn.rs`: where on the body a tattoo is drawn
- `src/special.rs`: for whom a mod made something
- `src/catalog.rs`: all that is known about each look, with the corrections of the user
- `src/general.rs`: what people get by chance, by the shares, and what is made for them
- `src/dice.rs`: chooses as the engine does
- `src/choices.rs`: what a rule can give, and to which groups
- `src/why.rs`: why somebody gets a look, or none
- `src/others.rs`, `src/presets.rs`: what is already set for OBody NG and OSkin NG, and which presets they use
- `src/bodygen.rs`: who has a shape from RaceMenu
- `src/files.rs`: what is in the Data folder, loose and in archives
- `src/paints.rs`: finds the paints and tattoos
- `src/pictures.rs`: small pictures of them
- `src/colours.rs`: the colour of each skin
- `src/skins.rs`: the skins, and for whom they are
- `src/clothes.rs`: finds clothing without morphs
- `src/shapes.rs`: the sliders of a preset, compared with the body
- `src/size.rs`: how much larger or smaller they make it
- `src/figure.rs`: a body in underwear, its light and its picture, also for `outfits`
- `src/cloth.rs`: the smooth cloth over it
- `src/form.rs`: where the parts of a body are, and its outline at each height, also for `outfits`
- `src/shape_kind.rs`: which type a shape is ("Athletic"), by its name, its sliders and how it changes the body without a preset, also for `outfits`
- `src/shown.rs`: what shapes look like, for a window
- `src/played.rs`: what the log of the engine says about the last game
- `src/list.rs`: the list for our engine
- `src/write.rs`: the files for OBody NG and OSkin NG
- `engine`: our engine, with its own [README](looks/engine/README.md)
- `src/shared.rs`: takes the names of the bodies, the rule about children's names and the reader for BodySlide from the files of `outfits`,
  and the groups of people and the readers for the rules of SPID and SkyPatcher from those of `clothing`

None of these tools has been tried on the Data folder of a real game yet. Try them on a copy first.
