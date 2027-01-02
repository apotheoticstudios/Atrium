# How the links between the tools are built

What the tools give each other, and what Atrium does with it. Change this file in the same commit as the code.

## 1. The list of a tool

What the user decided is in one file at the top of the tool's own mod: `Atrium outfits.json` (new), `Atrium clothing.json` and `Atrium looks.json`.

- **The list in the tool's own mod counts if that mod is on. Else the one that wins in the folder `Atrium lists/`**, which "Make a mod to share" writes (section 9).
- **A tool is in use in a profile if it has such a list there.** Nothing else is remembered about it.
- With a list the own mod stays on, even if nobody gets anything. Then the list is all that is in it, and the tool works again as soon as the mods are back. NPC looks keeps its other files too: they also say who stays as they are.
- Without any rule the own mod is turned off. If `Atrium lists/` has a list too, the own mod stays on with an empty one, or that other list would come back.
- What a window has not saved yet never counts for Update.

`Atrium outfits.json`, from the answer of `atrium-outfits`, whose README says what the words mean:

```json
{
  "bodies": [],
  "presets": [],
  "sets": [],
  "prefer": [],
  "leave": [],
  "without": [{ "mesh": "", "sets": [] }],
  "noFiles": []
}
```

`bodies`, `presets`, `sets`, `prefer` and `leave` are the answers of the user, and all can be empty. The last three are only there if something was chosen. `without` are meshes that only have files for another body, `noFiles` those that have none and do not follow the body. Both are from the last build, or from the last
Update that had nothing to build.

**In the code:** `list_of` in `update.rs` finds the list of a tool, `OWN` has the three tools with their files. Problems knows these files (`is_list`), so a mod with nothing else in it is fine.

## 2. Whose results count

A result is the mod that a tool made. What does not count is left out as if its mod were off, so **the file below it counts instead**. The same goes for its plugin in the load order.

| Tool        | Counts the results of                                                                                                   |
| ----------- | ----------------------------------------------------------------------------------------------------------------------- |
| `outfits`   | Nobody. Only whether `AtriumLooks.dll` is there, because then it builds the plain body                                  |
| `clothing`  | `synthesis`, `outfits`                                                                                                  |
| `looks`     | `synthesis`, `outfits`, `clothing`                                                                                      |
| `pgpatcher` | `outfits`                                                                                                               |
| All others  | Nobody. Our plugin in the load order does not count either: DynDOLOD must not ask for 50 minutes because of new outfits |

No tool ever counts its own result. **Built:** `counted` in `health.rs` has this table.

This is only for the question whether something is out of date (section 3). The programs themselves always see the whole profile, as section 5 says. With the results of some tools left out, NPC clothing would miss a patch of Wrye Bash or xEdit,
and it needs its own last plugin, so that the same outfits keep their IDs in the save.

## 3. Out of date

- `inputs` in `health.rs` gets the kinds `outfits`, `clothing` and `looks`. Each has what its program reads from Data, and no more. `clothing` and `looks` also count `people` (section 6).
  `clothing` leaves out textures on purpose: it only looks at the colours of pieces that it combines, and a new texture alone is no reason to make all of it again.
- After a run that went well the digest is kept for the profile, also if nothing changed, together with the version of the result that is on then (table `seen`, `saw` in `update.rs`).
  In use without a digest means out of date, for example after a collection. A copy of a profile has the same results, so it gets a copy of the digests too.
- **Two faults that were there,** both now with a test: PGPatcher was called out of date right after its first run, because it wins the files that it read, and DynDOLOD because of its own plugin.
  The digest in the events is `reads` now. The old ones are not compared any more, so nobody gets a false alarm after the update.
- Problems lists our tools only when the profile is deployed. Before that the deploy does it.
- **Built** for all three.

## 4. Update

One function behind the button Deploy, Launch, the button **Update** in Problems, and saving in a window:

1. If mods of the profile are not deployed yet: deploy.
2. `outfits`, `clothing`, `looks`, in this order: each one that is in use and out of date runs once, with its saved list. It sees the new results before it through `--over` (section 5).
3. If a result changed: deploy once.

**In the code:** `update` in `update.rs`, `refresh` in `deploy.ts`. The request makes one result at most, and the page asks again until nothing is left. So a change that the user makes meanwhile is kept.

- If nothing is out of date it starts no program, says nothing and costs no time that anybody notices.
- Each tool runs once at most, and the second deploy starts nothing again.
- **`outfits` builds by itself too**, since it needs no BodySlide and only seconds. Deploy and Launch ask nothing. What only BodySlide can build stays out then, and one note says how many, once. The button Update asks about BodySlide, as the window does. If only the user knows which body or preset it is, nobody asks here, because a yes would not help.
- The windows stay as they are: each saves its own result and calls `maker.deploy`. Update is behind that.
- In Rust it calls `keep_outfits`, `keep_clothing` and `keep_looks`, as the windows do.
- If a step fails, its last result stays, and the steps that count that result wait. One note says what and why, and Problems keeps the button.
- If nobody gets anything now, only the list stays in the mod of the tool, as section 1 says (`keep_list`).
- If the plugin in the last result of `clothing` then needs a mod that is gone, that result is turned off, and the same note says so. Skyrim would not start with it.
- The launch check comes before the deploy. A plugin of ours that needs a gone mod must not stop Launch there, because Update repairs it. Right before Skyrim starts it counts like any other.
- The copy of a profile that "Find a broken mod" makes keeps its results as they are, or the search would compare something else each time.
- Skyrim and the tools cannot start meanwhile. Cancel ends it and keeps the last results.

## 5. `--over <file>`

`atrium-clothing` and `atrium-looks` take it with each command that reads Data. The form is that of `--beneath`: one line for each file, with its path below Data, a tab, and where it is. **Nothing after the tab: that file is gone.**

- These files count as if they were in Data, above all that is there. Upper and lower case do not matter.
- Only our own results are in it: meshes, SPID's files, one plugin, and the lists. So only what reads plugins, SPID's files, meshes and the lists needs to know it. Which plugins are active only says `plugins.txt`, as always.
- `ready_for` in Atrium writes it, so the windows see the same as Update. In it is each file of the profile that is not the deployed one: new and changed files with their place in the library, and gone ones with nothing, or with the file of the game that comes back.
- **Built** for `atrium-clothing`, there with `choices`, `why`, `plan` and `write`. It counts for all that the program reads, also for the rules of SkyPatcher and the version of SPID. `atrium-looks` has the type `Data` at its calls already, but does not take the option yet. When it does, take the `shortcut:` out of `Ready::command` in `clothing.rs`.
- **In the code:** `picture` and `model` of `atrium-clothing` take it too, and a mesh by its path, like `meshes\armor\knights\BlackBoots`. So a window can show what BodySlide built before it is deployed.
- One shared type in `plugins/` takes the place of the folder in `Game::read_everything`, `look_for_meshes`, `spid::read` and `skypatcher::read`:

```rust
Data::new(folder)                    // without a list
Data::over(folder, list)             // with the file of --over
data.find("meshes/a.nif")            // where it is, or None
data.files("SKSE/Plugins")           // the names in one folder as they are spelled, and where each is
```

Whoever changes a shared signature also changes its callers in the other tool, in the same commit.

## 6. People

One record for each profile, kept by Atrium in its database. It goes away with the profile, and a copy of the profile gets a copy.

```json
"people": { "never": ["<ID as text_id writes it>"], "followers": false, "tags": { "<ID>": { "work": "cook", "standing": "rich" } } }
```

- Both programs read it as an optional field of their list. So it is in both saved lists, and a collection has it.
- `never`: this person gets nothing from the tool, whatever the rules say. Some people have several records, such as Ulfric for the city and for the battle.
  Both programs name them in `other_records` of the person, by `several_records` in `clothing/src/person.rs`, and a window puts all of them into `never` or takes all out.
- `followers`: only if it is on, a rule can reach somebody who can follow the player. `atrium-clothing` and `atrium-looks` use the same `can_follow`, and a single rule has no such field any more.
- `tags`: what the user knows better about somebody, for all records of this person. The words are those of `clothing/src/tags.rs`. It is only there if something was corrected.
- It is kept as soon as it is pressed. Both tools are then out of date, so the next Update applies it. **Undo changes** in one of the windows brings back what its last saved list has, unless the other list has the choices of now (`people_before`, `setPeople`).
- A profile without a record takes it from its lists: whoever is in one of them stays in `never`, and `followers` is only on if all of them say so.

## 7. The card for one person

- Each person in the answers of both programs, and in what Atrium passes on, has an `id`. Many have the same name.
- `atrium-looks why … --json` answers as JSON, as `atrium-clothing why` does.
- One request in Atrium asks both programs about one `id`, with the saved lists and `--over`. A program that is not there is left out, and NPC looks without a list too. NPC clothing answers without a list, because other mods dress people as well.
- One component, `ui/features/Person.tsx`, for both windows: a press on a name shows below it who decides the clothes, shape, skin and paints, and why. **Never change** stands beside each name.
- Both programs refuse whoever is not surely an adult. The card passes that on and shows nothing else.

## 8. Open a tool at one place

- `opener(kind, at?)` in `App.tsx` gives what a button does: it closes the open window and opens the other. `popup` has `at`, a text. Mod settings puts it into its search field.
  `skee64.ini` has some names twice, such as `iNumOverlays`. Then `at` is `iNumOverlays:Overlays/Body`, the name with its headline.
- NPC looks uses it twice: "These clothes cannot follow the shape" opens `outfits`, and a wrong value in `skee64.ini` opens `settings` with the name of that setting.
- If that tool is not ready, `opener` gives nothing. Then there is no button, only the text.
- All four windows have the same frame: the state in one line, one main button, then the lists. New messages show inside the open window.

## 9. The lists in "Make a mod to share"

- `save_mod_settings` also writes `Atrium lists/outfits.json` (only the answers of the user: `bodies`, `presets`, `sets`, `prefer` and `leave`), `clothing.json` and `looks.json`, from the lists of section 1. The other place means that they never conflict with the results.
- Never a mesh, a plugin or a file for SPID: they come from the mods of others.
- Lists alone are enough for such a mod. The window says in one line which go along.
- A list that is as another mod brought it is left out. It would hide the newer list of that mod after an update.
- A damaged list is left out too, because no tool can read it.
- On the other PC the tools are then in use. NPC clothing and NPC looks run with the first deploy, and the outfit builder asks.

## 10. From which mod, and any skin mod as a choice

Most skin mods write the same files, `textures/actors/character/female/femalebody_1.dds` and so on. So Data only has those of the mod that wins, and the others lie in Atrium's library.

- `atrium-looks` takes `--skins <file>` with `choices`, `why` and `write --json`. A line for each such file of each mod that is on, also of those that lose: **the mod, a tab, the path below Data, a tab, and where the file is. Nothing after the last tab: it is the one in Data.**
  Only files in folders like `female`, `male` or `nordfemale` are in it. The mod with the highest priority comes last, as everywhere in Atrium.
- It also takes `--mods <file>` with the same three. A line for each file that can have a tattoo, all below `textures/actors/character` and each `.bsa`: **the path below Data, a tab, and what the mod that wins it is called.** The name of the mod often is the only one that says for whom a tattoo is, or that it is hair.
- **A mod is a skin** with its own name if it has the colours of body, hands and head for one sex. Normal maps and the other two kinds only count if the mod has them for all three parts too. So nobody gets parts of two skins.
- **The one whose body wins is what everybody wears now**, with all that the user has put on top of it. It is a choice too (`"now": true`) and changes nothing.
- The files of all others need a place of their own in the game: `textures/Atrium looks/<mod>/…`. The program does not copy them. `write --json` names those that are really used in `files`, each with `to` and `from`, and Atrium puts them into the mod. In the library each file is there only once.
- **Vampires** have a head of their own. A skin with a head but not theirs is not given to them.
- With OSkin NG there is none of this, because it chooses the skins and only knows its own packs.
- Each shape, skin and tattoo in `choices` has `file`, the file in Data that it is from, or the archive. Atrium turns that into `mod`, the name of the mod that wins it. A skin of this section has `mod` already.

## Clothes that fit, and fields for the window

- **Clothes that fit the body:** "Dress everyone" first takes what the outfit builder made or could make for the installed body, then clothing with `noFiles`, and what is in `without` last. A rule that names an outfit still gives it, and the plan says that it is for another body.
  `atrium-clothing` reads `without` and `noFiles` from `Atrium outfits.json` in Data, or through `--over`. A mesh is named as `atrium-outfits` prints it. The rest of the file does not matter to it, and without the file nothing changes.
- **New fields of `atrium-clothing` for the window:**
  - `place` for each thing in `mods` of `choices`. What is not for the body, such as a cloak, goes into `outfits` of the rule beside the clothes. Everybody whom one fits then wears it over them.
  - `group` for each person in `npcs` and `not` of `plan`: the name of the first group that they are in, as in `groups` of `choices`. Missing if they are in none.
  - `as_picked` of `plan`: `{ "Bandits": 3 }`, how many of a group are in neither `npcs` nor `not` although they change, because the game makes them from others who are there. Missing if there are none. The window adds them to "n of m people".
  - `not` also has those whom `own_look` leaves out, with the reason. `title` for each of `mods` is from Atrium itself, not from the program: what the mod is called there.

## Tests that must be there

- A child stays out everywhere: with clothes that only come through `--over`, with "Followers too", and as the `id` of the card.
- One new clothing mod: Update deploys twice at most and all three results fit. A second Update starts no program.
- A step that fails: the last result is still there, the steps after it did not run, and there is one note.
- No tool is out of date right after its own run, PGPatcher and Pandora included.
- Without the new programs beside Atrium nothing changes for anybody.
