# Atrium development plan

Target Windows and Skyrim Special Edition first. Build on macOS against synthetic files. Verify deployment, tools and launching on Windows before calling them supported. The app uses Tauri 2, Rust, SQLite, React and TypeScript. No hosted Atrium service or mandatory Atrium account.

## First demonstration

Import two local archives containing the same texture. Create profiles A and B. Drag the second mod above the first in B. Show which texture wins in each profile and why. Preview, apply to a disposable directory, switch back, then purge. The original files must match their initial hashes. Deleting B must leave A usable. Run the demo offline.

## Work order

| Stage               | Codex                                                                                           | Claude 1                                                | Claude 2                                                       | Exit test                                                                                            |
| ------------------- | ----------------------------------------------------------------------------------------------- | ------------------------------------------------------- | -------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------- |
| 0. Design           | Own contracts and fixtures                                                                      | Review storage and recovery                             | Review user flows and accessibility                            | Resolve both reviews and freeze contract v1                                                          |
| 1. Foundation       | Scaffold desktop app, CI and typed commands                                                     | Implement SQLite migrations and profile references      | Build profile picker, library and mod list with fixtures       | Restart preserves selections and pinned versions                                                     |
| 2. Local library    | Validate archive inputs and connect UI                                                          | Extract ZIP to temp, hash, deduplicate and publish      | Add drop zone, bookmarks, import progress and cancellation     | Duplicate import stores one payload. Reject traversal, links and oversized expansion without residue |
| 3. Conflict preview | Implement ordering and explanations                                                             | Index paths and compute filesystem changes              | Build priority editor, file winners and preview                | First demo passes through preview. Cycles block apply and show a path                                |
| 4. Deployment       | Integrate apply, switch and purge                                                               | Implement journal, backup and recovery                  | Display external changes and recovery choices                  | Full demo passes including simulated interruption after each write                                   |
| 5. Skyrim           | Detect game, edition and runtime. Add launch and tool registry                                  | Isolate saves, INIs, plugin lists and generated outputs | Build setup wizard, tool dashboard and launch checks           | Windows test switches two profiles without cross-writing saves or settings                           |
| 6. Modding tools    | Integrate LOOT and match SKSE to runtime                                                        | Add 7z, FOMOD variants and tool output capture          | Add installer choices, plugin order and missing master details | Different choices from one archive coexist. A missing master blocks launch with a remedy             |
| 7. Nexus            | Verify API, authorisation, attribution, download and distribution rules before live integration | Queue, resume and verify downloads                      | Build in-app discovery, file selection and browser fallback    | Test denied access, expiry, rate limits, cancellation and offline library use                        |
| 8. Release          | Package Windows build and run restore drill                                                     | Snapshots, version rollback and manifest import         | Profile export, update comparison and diagnostics              | Restore on a clean test setup. Report unavailable files without silently substituting versions       |

After release, prioritise read-only Vortex and MO2 migration previews, troubleshooting by disabling groups in a cloned profile, then more games. Measure import time, startup and scroll responsiveness with 2,000 synthetic mods before optimising.

## Decisions that affect data safety

- Store archive identity, installed variant and profile selection separately. Key variants by archive digest, installer choices and installer version. Pin profiles to variant IDs. Keep generated files private to the profile.
- Treat loose file priority and plugin load order separately. Later rows win loose files. Explicit per-file selections override priority. Translate ordering rules into a stable topological sort using row order for ties. Show the resulting order before saving.
- Start with copies into a disposable target. A hardlink shares writes with its source. Test same-volume hardlinks only against expendable staging copies, keeping canonical files isolated. Measure the space cost before selecting the default.
- Acquire one game lock. Recheck the preview against current state. Record ownership, previous hashes and backups before changing files. On restart, reconcile unfinished operations before allowing another deployment. Preserve unknown and externally changed files for review. Purge only verified managed files and restore originals.
- Offer compatible tools during setup. Show source, version and destination. Automate installation only where permitted. Keep manual selection available. Never run a downloaded executable during import.
- Keep tokens in OS credential storage. Store stable source IDs or public page links in exports. Exclude credentials, signed download URLs, saves, absolute paths and mod binaries.

## Reference investigations before implementation

Record the commit, relevant files, behaviour, tradeoff and licence for each investigation. Use original implementations unless reuse has been cleared.

1. [Vortex](https://github.com/Nexus-Mods/Vortex) is primary. Trace install → staging → conflict rules → deployment manifest → external change → purge. Repeat with a profile switch and failed install. Separately trace Nexus handoff and game extensions.
2. [MO2](https://github.com/ModOrganizer2/modorganizer) — compare profile persistence, file winners and priority editing against the same fixtures.
3. [Bethesda plugin](https://github.com/ModOrganizer2/modorganizer-game_bethesda) — map game directories, archive handling, save discovery and plugin state.
4. [r2modman](https://github.com/ebkr/r2modmanPlus) — study portable profile exports and missing dependencies.
5. [Nexus Mod Manager](https://github.com/Nexus-Mods/Nexus-Mod-Manager) — examine interrupted installation cleanup and original file restoration.

## Integration routine

Codex owns shared schemas, dependencies, app entry points, CI and integration. Claude 1 owns crates/storage and crates/deploy. Claude 2 owns ui/features and ui/tests. Each Claude worker uses a separate local Git clone and runs its own checks. Codex integrates the reviewed files in the main checkout. Each contributor returns changed paths, tests run, failures and open decisions. Codex checks both changes together, runs the stage exit test and records the result before advancing. No pushes or publication during planning.

After each completed phase, Codex reviews the diff, commits the phase changes and pushes to `origin/main`. Then it starts a run, as below. Keep credentials, local proposals, build output and unrelated edits out of the commit. If the remote branch has advanced, reconcile the changes before pushing. Never force-push.

### Tests and builds on GitHub

A push starts nothing on GitHub. Run the [checks](README.md#checks-and-packaging) on your Mac before you push, as GitHub has no Mac job. When a task is finished and pushed, start the whole Windows run once:

```sh
gh workflow run phase1.yml --ref main
```

If a build goes into the VM, start this one instead. It is the same run, and also builds the two versions for a [spare copy of Skyrim](#real-game-folder):

```sh
gh workflow run phase1.yml --ref main -f game-folder=true
```

- After a change in `tauri.conf.json`, first run `npm run tauri -- build --debug --no-bundle --ci` on your Mac. It refuses what it does not know, and no other check sees that.
- Nobody waits for the result. Go on or end your session. Whoever sees a run that failed fixes it.
- Only a build for the VM has to wait until `verify` has passed. That small job comes last and fails if a job with tests or checks failed, was skipped or was cancelled. `atrium-windows` may be there earlier, so it says nothing about the tests.
- A run takes about ten minutes. Its jobs run side by side, each on its own computer: the tests of the library (`atrium-storage`), all other Rust tests, the page tests, the checks with the debug build, the tools, and their parts for the game. A new crate needs no change here, its tests run with the other ones.
- GitHub keeps the compiled code of other people between runs, apart for each job. A new version of Rust or a change in `Cargo.lock` or a `Cargo.toml` starts it anew, so the next run takes longer. Atrium's own code is always compiled anew. The first run that passes on `main` saves these files. A pull request can read them but saves none.
- GitHub's computers differ: the same run can take nearly twice as long on a slow one. Compare the time for compiling before you look for a slow test.
- A change that only touches documents needs no run. `[skip ci]` in a commit is no longer needed.
- A run takes the newest commit of `main` at its start. Runs never cancel each other, so that one is always tested and no build is lost.
- Each of these runs has the download `atrium-windows`, for five days. A pull request starts its tests automatically, but has no such download.

## Stage 0 decisions

The two [review reports](docs/team/reviews/run-ZseBKD) informed the [v1 demo contract](docs/team/contract.md). Stage 1 starts with typed commands and fixture data. Storage implements the profile tables and migrations. Interface builds the picker, library and ordered rows against the same fixture. Show selected and deployed profiles separately. Keep drag and keyboard changes in a draft until Save. Preserve drafts on stale revisions. Provide Move buttons, Alt+Arrow shortcuts and spoken position changes. Show file winners even for unchanged files. Defer the Plugins screen to stage 6.

## Phase 1 foundation

The sample workspace targets one game. Its local database and synthetic catalogue are separate from future real installations. The workspace command accepts the tagged actions in ui/types.ts. Rust rejects invalid profiles, stale revisions and duplicate versions of the same mod family. A saved profile and the selected profile ID change atomically. Opening a draft has no effect on any game.

### Reference notes

- [Vortex profile state](https://github.com/Nexus-Mods/Vortex/blob/50655f6e3d8233a090ede6ba645646baf055f96d/src/renderer/src/extensions/profile_management/reducers/profiles.ts) and [profile switching](https://github.com/Nexus-Mods/Vortex/blob/50655f6e3d8233a090ede6ba645646baf055f96d/src/renderer/src/extensions/profile_management/index.ts), GPL v3. Vortex tracks per-profile mod enablement and activation, with a deployment step in the switch flow. Atrium keeps profile selection separate from deployment so inspecting a different loadout leaves the game alone.
- [MO2 profiles](https://github.com/ModOrganizer2/modorganizer/blob/4ba22f0d8b6f9e08e44008b8395cd774551b4ebe/src/profile.cpp), GPL v3 or later. MO2 inverts the ordering when reading and writing modlist.txt. Atrium stores explicit positions in display order, including disabled rows. A later migration adapter should handle that inversion at import only.
- Both investigations informed behaviour. No upstream source code was copied. The deployment, game-specific and portability investigations remain in their respective phases.

### Division of work

Claude 1 supplied schema.sql, rows.rs and the row-level tests. Claude 2 supplied ProfilePicker.tsx and order.ts. Codex reviewed and integrated those files, built the rest of the desktop application, and added the cross-layer tests. Source proposals land in separate ignored folders. The launcher never executes or installs a proposal. The normal app does not require Claude accounts.

## Phase 2 local library

The app opens an empty local catalogue with a Default profile. The native picker and window drop handler issue tokens for local ZIPs. The webview supplies a token and mod metadata. Import runs on a worker thread and reports progress for the matching token. Importing never changes a profile or runs an installer.

The importer copies and hashes the ZIP in private staging, checks the directory and member limits, then streams files into objects named by SHA-256. The manifest preserves archive paths for inspection. Treat them as archive-relative until an installer determines the game-relative paths. A ZIP that is imported as it is has one variant, named after its digest. [Installer choices](#installer-choices) add others from the same ZIP.

A mod is in the library once, and profiles only refer to it. The same archive is recognised by its digest, and another archive with the same files and version is the same mod too, whatever its name. A folder of another manager is compared by its files alone, unless its profile would then have two versions of one mod. Three things stay apart: another version with the same files, because looking for updates needs to know which one it is, mods that are known to come from different pages on Nexus Mods, and what a collection changes in a mod, because its place in the order counts.

A writer lock serialises library changes. An operation waits up to two seconds for it before it fails with `LIBRARY_BUSY`, because on a Mac a program that is just being started shares the lock for a moment. What the windows of the four tools ask for waits for as long as it takes (`windows` in `requests.rs`, `library::patient`). `src-tauri/src/requests.rs` tells these windows what they wait for, and `Bench.tsx` shows it in place of its own sentence, such as “Waiting: Building outfits, 137 of 1,820”. SQLite records versions, file references and bookmarks. Ordinary failures and cancellation roll back new objects and leave shared files intact. A forced process exit leaves a staging folder behind. Imports and removals first list the objects they add or delete in that folder. The next start takes the writer lock, deletes the listed objects that no version uses, then deletes the folder. It leaves unlisted objects alone, because a catalogue restored from a backup may not know them yet. Importing a known ZIP again checks its objects and replaces the missing or damaged ones. Every object reaches the drive before the commit that lists it.

The desktop opens the library on the first command. If that fails, the window shows the reason and a **Retry** button.

### Reference and contributors

[Vortex InstallManager](https://github.com/Nexus-Mods/Vortex/blob/50655f6e3d8233a090ede6ba645646baf055f96d/src/renderer/src/extensions/mod_management/InstallManager.ts#L1806-L1941), GPL v3, extracts to a temporary installation path and removes that path after processing. Atrium takes the same staging approach. It preserves the ZIP alongside shared file objects, which costs extra space but lets profiles reuse individual files across versions. The implementation uses original code.

Claude 1 supplied Windows path validation and its tests. Claude 2 supplied the metadata fields, file size formatting and version suggestions. Codex integrated both proposals, wrote the importer, catalogue and desktop commands, built the library flows and checked them against the Rust storage layer.

### Exit checks

The macOS checks cover duplicate ZIPs, shared files, independent pins across restarts, removal protection, cancellation during publication and verification, and rejection of unsafe paths, links, corrupt entries and excessive expansion. The packaged app imported two synthetic archives through the native picker, displayed both manifests and removed each unused version. Automated UI tests deliver drop events through the desktop adapter. The Phase 2 Windows and macOS GitHub checks passed on commit 8f74b14.

## Phase 3 conflict preview

The profile editor keeps manual order, priority rules and individual file choices together in a draft. Database migration 3 adds profile rules and file winners. Saving checks the original revision, references and graph, then commits all changes together. Clones get independent copies of the rules and choices.

[Vortex sorting](https://github.com/Nexus-Mods/Vortex/blob/50655f6e3d8233a090ede6ba645646baf055f96d/src/renderer/src/extensions/mod_management/util/sort.ts#L79-L124), GPL v3, translates before and after rules into graph edges, sorts them and reports cycles. Atrium implements a stable topological sort that uses manual row order for ties. Disabled rows keep their positions. A cycle returns a closed path for the UI and blocks saving. Rules attach to mod families. A file choice pins a specific version and overrides priority.

The preview resolves enabled manifests relative to Data and groups equivalent paths. Only the native picker supplies a comparison folder. The backend hashes winning files and existing target files on a worker thread, each only once while it stays unchanged, and reports blockers. The comparison is a read-only snapshot. Phase 4 must recheck the target identity, profile revision, source objects and destination paths before any write. `ui/features/deploy.ts` covers deploy, switch, purge, outside edits and recovery for a disposable folder.

### Division of work and checks

Claude 1 built the file index, winner selection, directory checks, hashing and storage tests. Claude 2 built the searchable conflict explorer, comparison results, keyboard navigation and component tests. Codex built the priority graph, database migration, draft handling, priority editor, desktop commands and cross-layer tests. Both workers used Opus 5.6 at xhigh with the standard tools, file edits and shell access in private project copies. Their logs, account mapping and working directories stay out of Git.

The isolated Mac app imported Oak and Snow, displayed one texture conflict, changed winners by order and explicit choice, then predicted one addition and one replacement. The test folder retained BASE and its unrelated notes file. Tests also cover old databases, stale saves, clone isolation, long rule chains, file aliases and blocked links.

## Phase 4 deployment

The app uses one writer lock per library. Choosing a disposable root records its canonical path and filesystem identity. On Windows that is the drive and file number. A Mac renumbers its drives, so only the folder's own number counts there. A preview binds an opaque ID to the saved profile revision, current deployment, file changes, original digests and blockers. Apply and resolution regenerate that preview under lock. Any difference requires a new preview. Hashes of files that did not change are remembered by file number, size and change time, and `known_files` keeps them for the next start, so only the first preview of a mod reads all its files. Atrium asks for these numbers once per file (`see` in `preview/target.rs`) and without opening it for reading, because Windows lets a virus scanner go through it first. The checks before anything moves run on several threads. The journal only relies on them for linked files and hashes everything else it moves. A root that was moved, deleted or replaced blocks every operation. `forget_target` then clears the deployment, its journal and any pending recovery from the database without touching a file. It refuses while the root can still be verified. Releasing an external edit protects the path across restarts and target changes until the user explicitly reclaims it.

The SQLite operation record precedes all target writes. The file journal records staging, moves and rollback. The engine verifies displaced bytes, uses exclusive moves on macOS and Windows, and keeps verified copies of everything it replaces in the library. Originals and outside edits go to `backups`. A mod's file only does if its copy in `blobs` is damaged. Files are handed to the drive one by one and flushed together before each phase is recorded, which relies on NTFS logging its changes in order. `side_by_side` in `journal.rs` links, moves and deletes four files at a time. The order between files never mattered, because `rollback` looks at each path by itself. After a failure no new file is begun. With a test probe all of it stays on one thread, so that a test can stop at a certain step. A failure names the file it is about. Publication writes only the rows of ownership that changed and clears the journal in one transaction. If rollback cannot verify a file, Atrium keeps the operation pending for review. Only managed files and empty directories created by Atrium are eligible for cleanup. Staging that another program holds gets a mark, and the next deployment deletes it. The recovery tests interrupt both writes and rollback, including stopping a separate process with the journal on disk.

`created_dirs` lists the folders that a deployment made, and a folder stays on it until it is gone. After every deployment, purge and recovery, and right before a launch, `clear_folders` deletes those that no deployed file needs, if they are empty. One that something uses does not stop anything, and the next time tries again, also after Atrium was killed in between. This matters because Skyrim crashes at the start if it finds a path in Data that is too long, counted with its own folder: 260 characters for a file and 258 for a folder, even if that is empty (measured with 1.6.1170). The launch check `path_too_long` finds such files of mods before a launch.

`preview/places.rs` knows four SKSE plugins that read their settings files at the top of Data until a certain version, and from then on only in a folder of their own: Keyword Item Distributor 5 (`*_KID.ini`), Base Object Swapper 4 (`*_SWAP.ini`), AnimObject Swapper 3 (`*_ANIO.ini`) and Crafting Recipe Distributor 5 (`*_CRD.ini`). `Winners::read` reads the version of the DLL that wins and gives the files at the top their new path, so the file list, the conflicts and the deployment agree. Without the DLL, or if its version is older or cannot be read, they stay. The library does not change. A name counts as the code of the plugins says: it contains the ending anywhere, in this case, and ends in `.ini`. One with `_DISTR` stays for Spell Perk Item Distributor. If a mod has a file in both places, the one in the folder counts. A saved file choice names the path that the mod itself has, `also` tells the page that path, and a choice for either one counts. `outdated` in the state of the deployment is true while files of an older Atrium still lie at the top, so that the same revision can be deployed again.

Previews, choices, deployments and recovery report their stages through the same callback as ZIP imports. Every report says whether the task can still stop. A deployment can until its staged copies are flushed, right before the journal records that files are moving. Until then only its staging has to go, so the folder is as it was. Recovery only reports. The desktop passes the reports on as `deployment-progress` events, and `cancel_deployment` sets a flag that is read between files. Launch checks and **Compare folder** compare the same files but show no progress yet.

Claude 1 supplied the file journal, disk operations and crash tests. Claude 2 supplied the deployment UI and component tests. The integrated screen combines its paged file search, operation filters and hash viewer with the workspace's existing deployment controls and native bridge tests. Codex integrated the profile planner, root identity checks, SQLite state, desktop commands, external change handling and end-to-end tests. The app launcher no longer starts Claude. The separate team launcher checks both identities and refuses duplicate work.

Files are hard links to `blobs`, so the library and the root have to be on one drive (`OTHER_DRIVE`). A purge, recovery and `forget_target` work without that. Writing to a linked file changes the blob as well. `Store::heal` then unpacks it from the archive into a new file, and the edit stays in the root as an outside change. That happens after a run or an outside change, before a launch, a preview, a folder comparison or a collection export, and when recovery needs the file. Moving the library within one drive links its files too, so the root keeps its links. Only a file that an archive in the library can restore is therefore linked. Versions named `made-` and `folder-` have none and are copied. Settings and logs in `SKSE/Plugins` are copied too, since Skyrim and SKSE plugins write to them all the time. Such a log is never an outside change either, because it is new after every start. The next deployment puts the one of the mod back, and a purge treats it as if nothing had changed. If two paths need the same contents, one is a link and the other a copy. On a drive without hard links every file is copied.

Plugins save their own settings during the game, so a changed settings file in `SKSE/Plugins` or `MCM` is no outside change either (`deployment/settings.rs`). Neither is the `Config.xml` of BodySlide, which Atrium and BodySlide both write to. It belongs to the profile that was deployed and to the mod that the file was from, and wins over the file of that mod whenever the profile is deployed, also after an update of the mod or a purge. Another mod with the same file gets nothing of it, so the settings of a mod that is off or deleted never reach the game. `kept_settings` names a file `<key>|<mod ID>`. Its rows without a profile say which mod each deployed file is from. An older Atrium wrote only the key, and such a row goes to the first mod that has the file. It also ignores the new names, so it can still open the library. The table has the digest, and `backups` its contents, which `journal::preserve` copies there before anything moves. The rows are only written together with the new ownership, so a deployment that stops leaves the file where it was. If the file is deleted in the game folder or has the contents of the mod again, the row goes and the one of the mod counts. A copy that is damaged counts as none.

Other changed files are still a question. **Keep the changed file** makes a mod of them, which wins over the others, and deploys. Otherwise a deployment takes the file over as it is (`Resolution::Reclaim`), copies it to `backups` and puts the one of the mod there, or the original if no mod has the path any more. The original always stays the one from before the first mod. Only a purge can leave a changed file in the folder (`Resolution::Keep`, table `releases`). The next deployment asks about it again, also if no mod has that path any more, and none leaves a row there. An older Atrium left such files when their mod was off, so a profile that is deployed next to them counts as `outdated`. If the backup of an original is lost, the deployment stops with `BACKUP_MISSING`, because the changed file must not pass for it. A deleted file is only a question while a mod has it. If a file already was like the one of the mod before Atrium came, nothing replaced it and it has no backup, so what becomes of it later is the user's own. `deployment/gone_tests.rs` compares a game that had a mod with one that never did, after everything that can happen in between, and presses Launch before and after each deployment.

Turning off or deleting a mod only changes the profile, and its files go with the next deployment. Launch deploys first unless exactly this revision is deployed (`DeploymentState::has`), and `game_path` checks that again right before the start, whatever the page thinks. So everything that changes which files a profile has must raise its revision. A restored backup counts on from an older one, so `adopt` never leaves a deployed revision that is higher than the one that the backup knew.

The tool **Mod settings** opens a window that changes the same files before the game starts (`crates/storage/src/mod_settings.rs`, `ui/features/ModSettings.tsx`). Atrium does not read or write them itself. A separate program, `atrium-settings` in [`tools`](tools/README.md), does that, and Atrium only looks for it beside its own file. With it, the tool is in Tools from the start (`BESIDE` in `launcher/from_mods.rs`). Atrium starts it as `list <Data> <first>`, `set <Data> <mod> <setting> <value> [<first>]` or `reset <Data> <mod> <setting> [<first>]`. `<first>` is a temporary folder with the settings files as their mods brought them (`originals`). It answers with JSON (`ui/modsettings.ts`), or with a sentence and the exit code 1. After 30 s, Atrium stops it. The window needs the deployed profile, and a change also needs the lock of the library and a closed Skyrim. For files of SKSE plugins, the library adds the name of the mod, and the program takes the default from the file in `<first>`. A changed file stays as it is when its mod is updated (`kept_settings`), so options of the new version are not in it. The list has them as `missing`, and the program adds all of them, with their comments, when somebody changes one. The new values are not in it either. So Atrium asks for the list again with the files of the last `EARLIER` versions in `<first>` (`earlier`), but only for files that were changed. A setting that still has the value of one of them, and not the new one, gets `stale` (`note_stale`), and the page offers it in **New from updates**. That needs the old version in the library. `needs` says which switch must be on for a setting to count, and `wanting` puts that into words, so that the page can turn the setting off. A number from a plugin's file can have `names` or `limits` from the comment beside it. The page shows a list or a slider, but any other number can still be typed. The list also has the keys that Skyrim uses itself (`game`), with those that the player changed in the game. The page keeps what each setting was before a change (`LOG`, on this PC, at most `LATEST`), so **Earlier changes** can undo it after the window was closed. `opener` in `App.tsx` gives what a button of another window needs to open a tool at one place, here with a text in the search, or nothing if Tools does not have that tool. A file in `MCM/Settings` that no mod brought is the same in all profiles, and the window says so. **From another profile** shows what is set differently in another profile. For that, `other_settings` puts the files that count there into a temporary folder like Data, and asks the program for its list. Only what this profile has of its own is in the answer. Of the JSON files and of those in folders below `SKSE/Plugins`, three kinds are settings: the known ones in `JSON`, those that belong to a plugin by their names (`is_of_plugin`, the same rule as in the program), and the INI files that the pages of mods for dMenu name (`paged`). The program says where the settings of such a page are (`file`). Many mods keep their settings in the save, where no program can change them. The program reads their menus from the scripts of the mods, with the values of a new game (`unseen`). For these, the program can have a part that runs in the game, sees the menus of a save and sets there what the user changed (`saves` in the list, the page **In every save**). It is in `tools/settings/engine`, and the page is only there if the program says `saves`. `make <folder>` writes that part as a mod, which Atrium puts into the profile and deploys. `keep <Data> <mod> <setting> <true or false>` says whether one setting is set in every save, all of a mod without a setting, or everything without a mod. With `take <Data> true`, the next save that is loaded gives all its settings to the others. What is wanted stands in `SKSE/Plugins/AtriumSettings.txt`, which belongs to the profile like other settings and goes along in **Make a mod**. The tests use `crates/storage/examples/atrium-settings.rs`, a small program with the same commands, so `cargo test` for a part of the tests needs `cargo build --examples` first.

The window shows a mod as SkyUI does (`Columns` in `ModSettings.tsx`): two columns with headlines, each line in the place that the program says (`at`), and what a setting is for in the line below. A window that is less than 960 px wide has one column. A choice between Off and On is a switch, also if the file has 0 and 1 for it. `Key` waits for a key or a button of the mouse, and says who else uses it.

**Make a mod** in that window needs no program (`save_mod_settings`). It takes the settings files (`is_settings`) that are not as a mod brought them, and `make_version` makes a mod of them that is above the others in this profile. Pressed again, it makes a newer version of the same mod, which `SAVED` in the record tells apart from others. Such a mod does not count as the one that brought a file, so names and defaults in the window stay those of the real mod. The files in the game folder stay as they are. Until the next deployment, `note_saved` remembers which files went into the mod, because what becomes of them in that time is newer than the mod, and `follow_saved` puts it into `kept_settings`. A later change only gets into a collection after pressing the button again. The mod also has what the user decided in Outfit builder, NPC clothing and NPC looks, as `Atrium lists/<kind>.json` from `list_of`, but nothing that those tools made. Lists alone are enough for such a mod. One that is as another mod brought it stays out, so that its updates count. Another profile starts with the last settings that no mod brought, and from then on each has its own. A file with a key, a password or a folder below `Users` is left out, because a collection goes to others (`is_private`). That is a guess from the names of the settings.

The windows of Outfit builder, NPC clothing and NPC looks have one frame, `ui/features/Bench.tsx`: a list at the left with a search, what is chosen beside it, one sentence at the bottom about where things stand, and one main button. Choices are tiles that are all there to see (`Tiles`). With more than 24 there is a search (`Choices`). A thin line in the list marks groups with a choice of their own. People with the same name, such as bandits, are one line in the list of people (`Everybody` in `Person.tsx`), and what is pressed there counts for all of them. If the mod is missing that does the work in the game, the main button installs it, turns it on or deploys it (`supply` in `App.tsx`). What Atrium asks or says meanwhile is inside the window (`inside`), so it stays open after **Save and deploy**.

The tool **Outfit builder** builds all clothing for the body of a profile, as BodySlide does (`crates/storage/src/outfits.rs`, `ui/features/Outfits.tsx`, `ui/features/builds.ts`). The work is again done by a separate program, `atrium-outfits` in `tools/outfits`. While it is beside Atrium, it is a tool like any other in the page Tools, with a pin (`BESIDE` in `crates/storage/src/launcher/from_mods.rs` and in `ui/launcher.ts`). Atrium adds it once by itself, and Run opens a window of Atrium for it, also while something else runs (`isOwn`). What waits there is in Tools, and Tools has a dot in the sidebar (`waits`). Nothing behind the window can be pressed, so notes and questions of Atrium are inside it. `helper.rs` finds and runs these programs. Atrium starts this one as `plan <Data> <output>` or `build <Data> <output>` with the answers of the user, such as `--body`, `--preset <body>=<name>` and `--prefer <type>`, which Atrium keeps for each profile. It answers with JSON (`ui/outfits.ts`) and the exit code 0, or 2 if meshes are missing, or with a sentence and the code 1. What the user does not choose, it chooses itself.

- The program builds almost everything itself. Atrium runs it with `--alone`, without a question. `bodySlide` in its answer is how many outfits only BodySlide can build. Only then the page asks for a second build with `bodySlide: true`.
- BodySlide is a program from a mod, so the desktop [asks before it starts](#starting-programs-1), as for every tool. `Store::program_of` names it. The build resolves it again, and does not start it without a yes or if it is another one by then. After a no, all others are kept, and these stay new.
- A build can take minutes. It holds `starting()` all that time, so no deployment changes the files under it, and nothing else has to wait. **Stop** and the end of Atrium close the input of the program, which then ends BodySlide too.
- The output is in `output/outfits_output` of the profile and stays there, because only what has changed is built the next time. `keep_outfits` makes the version `Outfits Output` of it, which wins like the output of every tool, and deploys it. If nothing is left to build, only the answers of the user are in it, as `Atrium outfits.json`. A copy of the profile starts with them (`saved`).
- After a build, each mesh in that folder is the same file on the drive as the object in `blobs`, by a hard link, and both are read-only (`share_outfits` in `outfits.rs`). So whatever makes a mesh again has to delete the old name first and never write into the file: `put` and `own` in `tools/outfits/src/make.rs` do that, also before BodySlide starts. What an archive of the library has too stays a copy, because such objects are also linked into the game, where programs write. Where links do not work, all of them stay copies. A folder from before that gets smaller with the next build.
- Before a build, the program compares the free space (`--free`) with what it will write, and writes nothing if that is not enough (`room` in `tools/outfits/src/main.rs`). Only outfits that are new or changed count. A mesh out of an archive counts with its own size and not with that of the archive.
- `Atrium mod.txt` in that folder has the version that was made of the last build. If the profile does not have it on, a build is needed, even if nothing else has changed.
- **All outfits** says one sentence about each, `stateOf` in `Outfits.tsx`, and the search finds its words. **Overridden** comes from `managed_files`: the game has another file than the one of the last build, and PGPatcher did not make it (`hidden` in `outfits.rs`). What a thing with that mesh is called in the game, its type, for whom it is made and how many wear it come from `atrium-clothing names` (`outfitNames`), asked once the list is opened. The list can be by mod or by type. None of it changes what is built. Without that program, all else works.
- **Versions** shows a picture of each version before it is built, from the mesh in `ShapeData` that it starts from (`shapes` of `choices`). The question for it is `<mesh> <set>><shape>`, so that `atrium-clothing` can judge the name of the outfit as well as that of the file.
- **After the build**, beside **Now** in the 3D window of an outfit that waits for a build, is the mesh as the chosen shape will make it (`outfitModel`). `atrium-outfits shape` writes it into a temporary file, and `atrium-clothing model` reads that with `--over`, so skin is left out as always. An outfit whose mod has no finished mesh has a picture of the one that it starts from (`shape` of `pieces`), and in 3D it is at once as it will be.
- **Own bodies** has the bodies that followers bring, from `noFiles`: files called `femalebody` or `malebody` in a folder of their own. The window never asks for a picture of a body.
- **Clothes without files for BodySlide** are built like the others if they have the skin of the installed body or, with CBBE and 3BA, that of the body of the game (`fitted` of `pieces`, `tools/outfits/src/fit.rs`). Their name is their path, so the window makes one from the file (`shown`). Whoever does not like one disables it. `--mods` therefore also names all `_1.nif` of mods, and `--beneath` also those of PGPatcher, which are made from ours.
- **Parts** has the outfits with something that can be taken off, such as a hood or pouches. The answers keep it as `off`, with the name of the outfit and of the part in BodySlide.
- **Previous build** in General brings back the build before the last one, with its answers (`last_outfits`). `Atrium before.txt` has its version. If the user chose something else since then, only the answers are kept, and the window builds again, which makes the same files. If the answers are the same, the mods were others, so no build can make it again. Then all of it stays, which takes little space, since most meshes are in both (`unlike`), and `Atrium build <version>.txt` has what each of them was built from.
- After a deployment, Data has the meshes of the last build in place of those of the mods. `--beneath` therefore names the file in `blobs` that would win without them, also below what PGPatcher made.
- A shape can move the body through an outfit. Right after a mesh is built, the program puts such skin back below the cloth, in the finished meshes (`through`). What it cannot repair is in the list **Poor fit**, and All outfits says where a gap was closed. It only knows skin that is in the mesh of the outfit itself, for somebody who stands still.
- Atrium looks again after each deployment and whenever its window comes to the front, since BodySlide can have changed something. The tests use `crates/storage/examples/atrium-outfits.rs`, a small program with the same commands.

The tool **NPC clothing** gives people clothes from mods that nobody wears yet (`crates/storage/src/clothing.rs`, `ui/features/Clothing.tsx`, `ui/features/dress.ts`). A third separate program, `atrium-clothing`, knows what the clothes of a mod are and who a person is. It is in `tools/clothing`, and a tool with a window in the same way as the outfit builder. In the game, the mod Spell Perk Item Distributor dresses the people. Atrium starts the program as `choices <Data> <plugins.txt>` or `write <Data> <plugins.txt> <rules> <output>`, both in a temporary folder. Before the rules comes `--over <file>`. It answers with JSON (`ui/clothing.ts`), or with a sentence and the exit code 1. Each save is a version of the mod with the files, and the list is in it. So **Earlier lists** needs no store of its own: `earlier_lists` reads the last ten different ones from the library, for all profiles together.

- **Dress everyone** and the sliders of the page **General** are `general` in the rules: how many of 100 women and men wear each type, and `others` for all who get new clothes like the ones that they wear now. A group with a choice of its own has a rule, which starts from `everyone` in the answer to `choices`. The first rule about somebody counts, so the page keeps the groups in the order of the program. A town (`towns`) stands behind the work of its people and before the townspeople. Lists from before General have a rule for each group. They work as they are, and the window shows them as General until a slider changes (`general` in `Clothing.tsx`). `Clothing Output` also has the rules in `Atrium clothing.json`, so a copy of the profile starts with them (`saved`).
- The types with their subtypes come from the program (`types`). `common` of a plugin of the game says how many clothes of a type the game itself has for a slider, if no mod has any. `ui/features/Kinds.tsx` shows the types as tiles, as sliders (`Sliders`, for NPC looks too) and as a bar with symbols and numbers (`KindBar`), which shows only one type of what is below it. **All clothes** has the things of all mods that way. The type of one can be changed there, or of all that are together. A type in the bar has its skimpy clothes in it (`isBelow`), unlike in a rule (`takes`). And `People` in `Person.tsx` is the list of people with its search for both windows.
- Each change of the rules asks again, and nothing in the profile or the game changes. The page compares the digests of the written files with the mod that is on (`needed`), so a mod with clothes that was turned off since then also shows as not saved.
- **What is not deployed yet counts too.** The file behind `--over` has a line for each file that the next deployment changes: the path in Data, a tab, and where the new file is. After the tab is nothing if it will be gone, or the file of the game that comes back.
- **Save and deploy** makes the version `Clothing Output` (`keep_files`, as for the outfits) and deploys it. If nobody gets anything any more, it turns that version off.
- The files can have a small plugin that needs the plugins of the mods with the clothes. Skyrim does not start without those, which Atrium already says before a start for every plugin.
- Clothes are chosen by their pictures (`ui/features/Garments.tsx`). They show the clothes alone, never a body. The page asks for 12 at once (`clothingPictures`), only for tiles that are on the screen, and keeps them until the game folder changes. Meanwhile there are none, and it asks again after that. The Outfit builder asks for its pictures by the path of a mesh in Data, but never for the body itself.
- **Turn around** shows the same clothes in 3D (`ui/features/Turned.tsx`, `ui/features/model.ts`). `clothingModel` brings the points, triangles and textures from `atrium-clothing model <Data> <plugins.txt> <men|women> <thing>`, or why there is none. It is drawn with the WebGL of WebView2 and no package, in the light of the pictures. Without WebGL, the picture stays.
- Each kind of thing has a symbol from `ui/icons.tsx`, always with its name beside it. NPC looks shows a shape as a plain figure as on a sign, wider or slimmer by its size, and a skin as its colour.
- `clothingPlayed` says what the clothes did when Skyrim ran last, in the same form as `looksPlayed`. The program reads that from the log of Spell Perk Item Distributor, which names each person since version 7.2. The page General of NPC clothing shows it, with the people who had nothing on or did not get their clothes, and each opens to choose something for them.
- A rule with `who.npcs` and `outfits` is about one person, and comes before the rules of the groups. **Specific outfits** gives a group only the clothes that were picked. `clothes` says what a mod or a single piece is, and `null` means that nobody gets it.
- The program leaves out children. No rule can change that, and Atrium has no setting for it.
- The tests use `crates/storage/examples/atrium-clothing.rs`, a small program with the same commands.

The tool **NPC looks** gives adult NPCs a shape of the body, a skin and tattoos that the mods of the profile have (`crates/storage/src/looks.rs`, `ui/features/Looks.tsx`). Its separate program is `atrium-looks` in `tools/looks`, and it works like NPC clothing: a tool in `BESIDE`, the same hook in `ui/features/dress.ts`, the same check of what is saved, and the version `Looks Output` with the rules in `Atrium looks.json`. This is different:

- The commands are `choices <Data> <plugins.txt>` and `write <Data> <plugins.txt> <rules> <output> --json` (`ui/looks.ts`). `write` ends with the exit code 2 if it made the files but something in the profile does not fit. The window shows that under "Good to know".
- **Give everyone a look** is one switch in the rules (`everybody`) for all who get nothing by a rule for a group. The program chooses what fits their body.
- **Each shape, skin and tattoo has a type**, an ID such as `tattoos/back/dragons`, and `by`, what decided it. Only the program knows the types and their names (`kinds` in `choices`). A rule can have a type in place of a name (`*/athletic`), so looks of new mods count too. `shares` are the sliders of General for women and men, `types` what the user corrected, for one look or for a whole file, and `old` the switch for old people. `ui/features/LookTypes.tsx` shares out the numbers like `Split` in `tools/looks/src/general.rs`: change both together.
- What a mod made for one race, group or person (`made_for`) goes to them by itself, and to nobody else by chance.
- In the game, a plugin for SKSE does the work. The program puts it into the files if it has it. If a mod is missing that the rules need, the window names it (`needs`) and nothing can be saved.
- The program leaves out children, and whoever it cannot be sure about. No rule can change that, and Atrium has no setting for it.
- **Never change** beside a name leaves this person alone, with all their records (`other_records`). Followers only get something with the switch **Followers** on the page General. Both are kept for the profile in the table `people` as soon as they are pressed (`crates/storage/src/people.rs`), and Atrium adds them to the rules as `people`. So they are in the list of the mod too, and a profile without a record takes them from there.
- In NPC looks, too, a rule with `who.npcs` is about one person, or about all with one name, and stands before the rules of the groups (`put` in `ui/features/Person.tsx`). A group that is turned off there has a rule with only `stay`.
- Somebody can be in several groups, such as an innkeeper among the townspeople. Only the first group counts, in both windows and both programs, so a rule for a group has `except.groups` with all groups before it (`apart` in `ui/features/Person.tsx`).
- The windows of NPC clothing and NPC looks ask their program again when they are open and the profile, or who never changes, is another one than at the last answer (`version` in `ui/features/dress.ts`). While they are closed, only a deploy or another list does that.
- A press on a name in the windows of NPC clothing and NPC looks says who decides the clothes, the shape, the skin and the tattoos of this person, and why (`ui/features/Person.tsx`). The request `person` asks both programs with `why`. It goes by the lists that are saved, deployed or not. Without a list of NPC looks that part is left out, but the clothes are always there, because other mods give some too. Both programs refuse whoever is not surely an adult, and then there is only that sentence.
- A problem that another tool can repair has `open`, with the kind of that tool and maybe a place in it. The window shows a button for it if that tool is there (`opener` in `App.tsx`).
- **Any skin mod is a choice.** Most skin mods have the same files, so the game folder only has those of the one that wins. The program gets a list with the skin files of each mod (`skins` in `looks.rs`), and names the ones that the looks need at a new place. Atrium puts them into `Looks Output`. The library has each file only once.
- Tattoos have small pictures (`tattooPictures`): the texture on a plain ground, never on a body. They are in the library beside those of clothes, and a new texture gets a new one.
- `looksPlayed` says what the part in the game did when Skyrim ran last: how many people had a look, or why nobody did. The program reads that from `AtriumLooks.log` in the user's Documents.
- For each shape, skin and tattoo the program says which file it is from, and Atrium turns that into the name of the mod (`mod`).
- The tests use `crates/storage/examples/atrium-looks.rs`.

**Update** makes the results of these three again when the mods change (`crates/storage/src/update.rs`, `refresh` in `ui/features/deploy.ts`). It is behind Deploy, Launch, saving in one of their windows, and a button in Problems.

- A tool is in use if the profile has its list: the one in its own mod if that is on, else the one that wins as `Atrium lists/<kind>.json` (`list_of`).
- `inputs` in `health.rs` has a digest of what a kind of tool reads. The table `seen` keeps it for each profile after every good run, with the version that was on then. If either is different, the tool is out of date.
- Results of other tools are left out of that digest as if they were off, except those in `counted`. So new outfits do not ask for another hour of DynDOLOD, but PGPatcher, which works with their meshes, should run again.
- One request `update` makes one result at most, and the page asks again until nothing is left. In between, the page loads the profile, so that a change of the user meanwhile is kept. The order is outfits, clothes, looks. At the end comes one more deployment, if anything is different.
- Deploy and Launch build the outfits `without` those that only BodySlide can build, so they ask nothing. The button in Problems is a `yes` to all: if some are left, nothing is kept yet, and the page asks for the same step again with `bodySlide`, which the desktop asks about, and after a no with `without`.
- If a tool fails, its last result stays, those after it wait, and one note says why. If Skyrim would not start with the last clothes, because a mod is gone that their plugin needs, they are turned off. A check before Launch says nothing about such a plugin, because this comes first.
- A copy for the [search for a mod](#finding-a-broken-mod) keeps the results as they are.

### Reference notes

[Vortex activation storage](https://github.com/Nexus-Mods/Vortex/blob/50655f6e3d8233a090ede6ba645646baf055f96d/src/renderer/src/extensions/mod_management/util/activationStore.ts) and [external changes](https://github.com/Nexus-Mods/Vortex/blob/50655f6e3d8233a090ede6ba645646baf055f96d/src/renderer/src/extensions/mod_management/util/externalChanges.ts), GPL v3. Vortex records the active file list, tracks leftovers after purge and classifies external changes before presenting decisions. Atrium stores its ownership records in SQLite and requires an explicit choice before taking back a released file. No source code was copied.

### Test boundary

Only disposable folders are supported. Use a local filesystem that supports exclusive renames, which means NTFS on Windows. Keep the folder and its parents stable while deploying. File identity checks do not protect against another program continuously swapping directories. Backups preserve file contents, consume disk space and remain available after purge. Crash tests simulate process interruption, not hardware failure.

Three tests do random things and compare the result with a simple model: `random_steps` deploys, purges, stops, kills and restores backups, `random_settings` switches between profiles with their own settings and saves, and `random_changes` edits files in `Mods`. A normal run only tries the first seeds. After a change to one of these parts, try more: `SEED=100 SEEDS=50 cargo test -p atrium-storage random_steps`.

## Front end

`ui/App.tsx` holds the open profile, saves its changes and works out files and load order again after every save. Each page is one file in `ui/features`, and `ui/design.css` has all styles. `ui/icons.tsx` has the icons, so `lucide-react` is no longer used. The front end added no dependency. Its fonts, Radio Canada and Red Hat Mono, are in `public/fonts` with their licences (SIL Open Font License 1.1), so the app never loads them from the internet.

- Changes save themselves after 250 ms, and before anything that needs the saved profile. They keep the ID of their profile, so a change that is still on its way never lands in the one that opens next.
- `ui/features/pairs.ts` turns the files that differ into pairs of mods. A pair has a winner once a rule between the two says so. What a tool made from the other mods wins without one, and `priority.rs` puts it behind them for that. The winning file until then is still that of the lower mod.
- `ui/features/deploy.ts` plans and applies in one press. What gets in the way becomes a notice with at most two buttons. **Launch** checks first and deploys if the folder does not match the profile, which `before` does: what comes after the deploy waits in `next`, also while a notice asks something, and starts once a button of that notice solved it. Cancel, and anything else that the person starts, drops it. Without a folder to deploy to, as in every normal build at first, the notice also has **Launch without mods**. Once a deploy goes to Skyrim itself, the backend refuses to start it without the files of the profile.
- While Atrium deploys, purges or undoes a deploy, `held` in `App.tsx` says why neither Skyrim nor a tool can start, and every button for that is off. The desktop holds the library meanwhile, so a start would fail there too. The other way round, a program can wait for administrator rights without the library, so `none_starts` in `src-tauri/src/launcher.rs` refuses a deployment until it runs.
- `turnTo` in `App.tsx` opens another profile for Profiles, a collection and the search for a broken mod, and deploys it unless the folder has it already. `after` in `useDeploy` does both as one run, so that everything of the line above counts from the first moment. The profile stays open if the deploy is cancelled or refused. Without a folder to deploy to, it only opens. A second switch during the first is refused before `during`, since there is one screen. `ProfileSwitch.tsx` covers the page meanwhile, but not for less than 300 ms. The page stays mounted below it. A new profile, a copy and the first step of a search only open: they have nothing to deploy yet, or wait for **Launch**. `editRows` and `save` go through other profiles with `select` too, and must not deploy.
- `ui/kept.ts` keeps what belongs to this PC in `localStorage`: the theme, column widths, whether Purge is pinned, last runs, pictures of profiles and the rows of the last deploy, which the **Changes** column compares with.
- A control whose command does not exist yet is disabled and says why. No page shows sample data.

### Reference notes

- MO2 at commit [4ba22f0](https://github.com/ModOrganizer2/modorganizer/tree/4ba22f0d8b6f9e08e44008b8395cd774551b4ebe/src), GPL v3 or later: `mainwindow.ui` for the layout, `modlistview.cpp` and `settings.cpp` for the row colours, and `modinfowithconflictinfo.cpp` for conflicts. The profile, mod list and filter sit on the left. Run sits above the Plugins, Archives, Data, Saves and Downloads tabs on the right. Selecting a mod marks the mods it overwrites green and the mods that overwrite it red.
- MO2 compares each pair of mods by priority. Atrium does the same in its effective order, so priority rules count. A file choice beats every other provider, and identical copies are not a conflict. Atrium also names the relation in text, because colour alone is not accessible.
- No upstream source code was copied.

### File lists in pages

The pages never receive the complete file list. The desktop keeps the last result, and `crates/storage/src/preview/pages.rs` answers from it. A check returns a summary: how many files each filter matches, the conflicts that each mod wins and loses, the plugins and archives at the top of Data, and every blocker. `preview_files` then returns up to 200 files around the visible rows or the selected file, after filtering and searching. `related_mods` says which mods the selected one overwrites and which overwrite it. Both only read the kept result. They need neither the library nor the queue, so browsing goes on while a folder is compared.

Every result has a number. A question about an older one fails with `STALE_PREVIEW`, and the page ignores that while a newer check runs. Rows on screen stay until the next ones arrive. A winner cannot be chosen from rows that belong to an older result, because they could name a disabled version.

### Limits

Each change to the draft works out all files again. One check runs at a time and replaced drafts are skipped. In a release build on macOS a check of 2,000 mods with 200 files each takes 0.6 s and returns 0.7 MB, where the complete list was 188 MB. The desktop keeps up to 0.35 GB for a list of that size, and twice that during the next check. The lists still render every row, but the browser skips those out of view.

The desktop rejects a library call while another one runs. `ui/queue.ts` sends calls in order, apart from those that open a dialog, cancel something or read the kept result. **Compare folder** opens a dialog, so queuing it could hold up Save. The checks wait until a comparison has finished reading files. **Compare folder** itself has no button in the new design.

### Requests

`Desk` in `ui/requests.ts` is the command `request` with the types of its answers, and the commands for a library that does not open. A new request needs a line in `Answers`. `useTask` in `ui/features/task.ts` follows the one that takes long, and `Confirm` shows its progress if it gets that `task`.

`ui/features/Rescue.tsx` moves the library and stands in for the app while the library does not open. `moveLibrary` answers `null` both after a move and if the user closed the dialog, so the page compares `libraryFolder` before and after.

### Problems

`ui/features/health.ts` asks for `problems` on every page: a second after the last change of the profile, the library, the load order or the test folder, after a tool or Skyrim has ended, and each time that Problems opens. It asks while no deployment, start, import or collection is on its way, and while Skyrim runs only if the person wants it. The sidebar is red while the last answer has a problem that stops Skyrim, and a check that runs does not change that. A profile that is not deployed is no problem, because **Launch** deploys it. `Store::problems` leaves that check out, and the button **Deploy** has a number or a dot instead.

`skyhud` in `health.rs` is the only check for one certain mod. The installer of SkyHUD suggests no preset, and without `interface/skyhud/skyhud.txt` it shows a warning in the game. SkyHUD is known by `SkyHUD.bsa`, `SkyHUD.esp` or, for its loose files, `compassmarkerart.swf`, a preset from any active mod counts, and Atrium never picks one, since that changes how the game looks.

A check has the lock of the library, but nothing waits for it. `library::lock` tells it to end (`Spare`, `is_idle`), and so does the start of an import, which reads its archive without the lock. It then fails with `CANCELLED`, and the page asks again later. The digests that it already has are kept, so a check without changes opens each file but reads none. `STRIPS` in `launcher/compat.rs` keeps which meshes have strips in the same way. **Check library files** reads all of them, so it only runs when somebody asks for it.

`from_check` in `health.rs` gives a launch check a title in plain words, the `fix` that would help and the `page` on Nexus Mods of a mod that would. `ui/features/fixes.ts` turns that into the one button of a problem, `wayOf`, for the page and for the notice of **Launch**. **Fix all** does what needs no question: it turns on what is in the library, as one step for Undo, and installs the rest. It never disables, updates or picks one of several, and it leaves alone what may not be needed. SKSE and SkyHUD lead to Browse instead, because only the person knows which file is right. `kindOf` in `Problems.tsx` picks the line at the left from the key. A key that it does not know is under Mods, so a new check needs a line there if it belongs elsewhere. **Reinstall** opens the stored archive in the import dialog.

The page asks Nexus Mods by itself what new and updated mods need, 15 pages at a time (`nexus_learn`). It remembers for a week which ones it asked about (`needs` in `localStorage`). Without an account it does not ask, and after an error it waits an hour and says why above the list. **Check requirements** runs `learnNeeds` for all mods of the profile.

`clashes` (`clashes.rs`) has the pairs of mods that do not work together, by `mod_id`, so they count for all versions and in every profile. The rules of Conflicts belong to one profile and put mods in an order, so they cannot hold this. **Does not work with** in the menu of a mod sets them. So does the rule `conflicts` of a collection, for mods that the library has. It has to name the file, because another file of the same page can be a patch. A profile remembers which pairs its collection brought, so one that the user took back stays away. `unmet_needs` adds a warning for each pair that is active. Deleting the last version of a mod deletes its pairs.

### LOOT and earlier states

`ui/features/loot.ts` asks LOOT while Plugins is open: once at the start and 800 ms after the last change, because the library waits meanwhile. It does not ask without a real Skyrim folder. The order of LOOT stays a suggestion until **Apply sorted order** sends it to `plugins`. A rule that makes LOOT unable to sort is taken back at once, with the reason. `parts` keeps only words and links of the Markdown that LOOT answers, so nothing from the internet becomes HTML.

**Back up** gives the newest record of a profile a note, and records with a note are never tidied away. **Restore** lists the last 1,000 records and compares one with now before it brings it back, with mods, rules and load order.

### Collections

An installation is one row of `collection_installs`: which revision, into which profile (or the name of a new one), and what the person left out. It is written before the first download, so nothing but the library is needed to go on after a restart, where every installation waits for **Resume**. A newer revision has no profile in its plan and goes into all profiles that have an older one.

`collections/run.rs` in `crates/storage` decides what is next from the plan, the library and the downloads, and touches neither the internet nor files. It answers with jobs: fetch, hold or drop a download, or install a mod from one. At most ten downloads are in the list, of which `atOnce` run, and eight mods are installed at once, and a mod only waits for those of an earlier phase. What went wrong with one mod stays with that mod, while a lost connection, a server that is down, a full disk or a missing account pauses everything. `src-tauri/src/collections.rs` does the jobs, looks again after each of them and after each change of a download, and tells the page with the event `collection-runs`. If nothing is left to do, the run is `settled`. The page then saves the open profile and calls `finish_collection`, which puts what is installed into the profile. This can be repeated: a mod that is installed later goes into the same profile.

`collect` in `src-tauri/src/downloads.rs` takes the archive of a collection into the library, and leaves the file of a mod to the installation that waits for it. A collection that no plan waits for, such as one that the website sent, only gets a note with **Install**.

`useCollections` in `ui/features/collect.ts` belongs to the app and not to the page, so an installation goes on while other pages are open. It makes one entry of all revisions of a collection and gives it one state and one next step, which the page shows without deciding anything. For a free account it hands the files to `getAll` in `useNexus`, whose `walk` leads through the pages. While a collection goes into a profile (`settling`), `editRows` in `App.tsx` waits, since a mod that is installed at that moment would otherwise write the old list back. What a profile has of a collection is worked out in the page from the installed versions, by the family of the mod. **Undo all** gives it back what differs.

`CollectionPage.tsx` is the page of one collection and stands in front of the cards, which stay mounted, so that **Back** finds the same place. `shelf.at` is the open one and has none by default. `ModTable.tsx` is the list there and in Browse, and `Lines.tsx` below it only draws the lines near the view and the one with the focus. Use it for every list that can have thousands of lines, and give it the height of each. `leaving` in `collect.ts` works out which mods go with a collection. A mod that was in the profile before the collection cannot be told apart and goes too. `leave_collection` takes the collection from one profile, and from the library with the last one.

`src-tauri/src/nexus/collections.rs` asks Nexus Mods for the list and the details in Browse, which needs no key. Descriptions of collections are Markdown, unlike those of mods, and `described` in `ui/features/BrowseCollections.tsx` only keeps their words.

In the test bridge, the request `collection` makes a collection from a `collection.json`, whose bundled mods need no download, and `drive` does what the desktop does with the jobs. `desktop` in `ui/tests/collections.test.tsx` has the downloads and the website for it. A new one is a restart.

### Logs

The page mixes the lines of `logs` with those of `read_logs` by time. `logs` tells of every new line. Files do not, so `useFollowed` asks for what is new in them every two seconds while the page is open. If one of the two has earlier lines that are not loaded, nothing before that shows up. **All** leaves the technical log out, because it repeats what the sentences of `logs` say. It is under **Details**.

`ui/features/Report.tsx` shows all parts of a report and sends back those that the person keeps. `saveReport` answers `null` whether the file was saved or the dialog closed, so the window stays open.

### Notes, sections and archives

`useNotes` keeps the notes and marks of all mods, and `useSections` the headings of the open profile. `ui/features/sections.ts` puts both headings and mods in one list of lines, moves them there, and splits it again for saving. The profile saves its rows first and then `setSections` writes the headings, since that needs the newest revision. Undo brings back both. Opening and closing a section is no step for Undo. Headings only show in the mod order without a search.

The page does not offer the `mark` of a section, but it keeps what is there.

`tree.ts` in `ui/features` makes the folders of **Files** in **Conflicts** from the paths, and the lines from what is open. `Ways` holds only what differs from all open or all closed, one for each filter and search. `Conflicts.tsx` draws the lines with `Lines`, as a `treegrid` where one line at a time takes Tab. The order of files and folders comes from `still`, which only changes when a filter is pressed. With 50,000 files, every step takes less than a tenth of a second on the Mac.

**Archives** in **Conflicts** reads the BSA archives with `inspect_archives` when it opens, and again after a change of the profile. The load order decides about these files, so nobody can pick a winner there. With `files`, a fixture of the test bridge holds the files that a test gives it.

### Runs

No page lists all events. **Runs** in Logs has the last 30 of the kinds that have a report or files, and `EventDetails.tsx` is the window of one. The library still records every kind, since the checks and the load order backups read them. `eventWords` in `ui/features/history.ts` has the words for every kind of event. A kind that it does not know shows its subject.

`useRuns` in `ui/features/runs.ts` holds the programs that run and reads them again with each event `run`. It shows a note when one ends badly. The app then reads the launch state again, which has the number of saves. `openRuns` has no number of the tool, so Tools finds it by its name. `RunReport.tsx` is a tab in the window of an event. `MakeMod.tsx` guesses which folder stands for `Data` from the names in it, and takes all of its files. In tests, `run` of the bridge writes files and ends with a code, as if a program had run.

### Finding a broken mod

`FindMod.tsx` has the window that starts a search and the panel above Problems that asks after each start. The library keeps the search, so the panel is there again after a restart, and from another profile it offers to go on in the copy. While Skyrim runs from that copy, `useRuns` hands the end of the run to the search instead of showing a note. "New since the last good run" compares the states of the profile through `compareProfiles`, which names mods, so the page finds the versions by name. `CheckFiles.tsx` has `verify` and `checkGameFiles`.

### Saves and INI settings

Both are windows of the active profile on Profiles. `Saves.tsx` asks the command `saves`, which needs the ID of the last check, so it reads again after each check. "Turn on" enables the first mod that `neededBySave` names for each plugin. A plugin that is off although its mod is on is left to Plugins. `IniSettings.tsx` collects the changes to all three files and sends them at once. `setIni` starts a missing file empty, and Skyrim then no longer uses the shared one. The page therefore only adds settings to a new `SkyrimCustom.ini`, and offers to import the others.

**Resolution** in Settings is for the computer and not for a profile, so the page keeps it (`ui/screen.ts`) and sends it with each `runGame`. `screen.rs` has the limits. The desktop asks Windows for the main monitor at that moment, in real pixels, and `hand_over` writes `iSize W` and `iSize H` into the `SkyrimPrefs.ini` that Skyrim gets.

- The profile and the shared file keep their own size, so "Leave as it is" brings it back. While Atrium sets another one, a size that the game or its launcher writes is not taken over.
- A start never fails because of the size. Without a monitor, with a write-protected file or before Skyrim's launcher has made `SkyrimPrefs.ini`, the size stays and the log of Atrium says why.
- SSE Display Tweaks replaces the size in memory, but only in a window or borderless. `tweaksSize` tells the page if its INI files in the profile do that. Atrium does not change them.

### Folders with names

`folders.rs` makes folders for people in the library. Atrium never reads through them, so they can be deleted at any time and come back: after each new, renamed or deleted profile, and at every start.

`profiles/<name>` is a junction to `profiles/<id>`, or a symbolic link on a Mac. The ID folder stays the real one, so no save ever moves, and it is hidden while it has a name beside it. `Profiles` cannot be a folder of its own, because Windows takes that for `profiles`. `safe` makes one harmless name out of whatever a person, an archive or a website wrote, and `free` puts a number behind equal ones. Only a link that leads into a folder `profiles` counts as one of Atrium's. **Move library** leaves the links out or takes them along with a new name of the whole folder, and they are made again at the new place. **An older Atrium says that the library has a link in it, and does not move it.** Everything else works there as before.

`folders/files.rs` fills `Mods/<name and version>` with hard links to `blobs`, and `Mod archives` with links to `archives`. Windows takes `Archives` for `archives`, hence that name. `Store::tidy_folders` does this for a worker of the desktop every five seconds. It compares every folder once after each start, and later only what is new. It holds the library as a `Spare`, stops at the next file as soon as anything else wants it, and does not begin while an archive is being unpacked or a program runs. So an installation makes no links itself.

- Writing to a link writes to the library. Files that no archive can restore are therefore read-only, and all archives are. **The mark belongs to the file and not to the name, so the one in `blobs` has it too.** It must not reach a file that an archive can restore, because the game may have that one as a link. What a deployment copies is written anew and never gets it. If an archive with the same file comes later, linking the file into the game takes the mark away.
- The other files can be edited in `Mods`. `heal` puts a new file into `blobs` and never touches the names in `Mods`, so whatever repairs the library first, **the change stays in `Mods` until somebody decides about it**. `fill` finds it, waits until nobody has written to it for five seconds, and gives the library its own file back. The worker sends the list as `edited`, and `ui/features/edited.ts` asks while nothing runs. `settle_edited` first saves the change as a version of its own, like **Capture**, and then puts the original back. If Atrium is killed between the two, the next start sees that the library has the change and does the rest.
- If the changed file is also the one in the game, `Mods` gets the original back at once, and the next deployment asks as it always did.
- When the user comes back to Atrium, `look_again` only reads the lists of the folders and compares those with something newer in them. An older file that was copied over another one with its old times can wait until the next start, which also compares the sizes. If a deployment or a repair comes upon it first, `follow_repair` tells the worker, so nothing is lost either way.
- A new name changes the time by which `known_files` recognises a file. `preview::keeping` carries the digest over, or the next preview would read the whole library.
- `folders.json` remembers which folder is whose, so that a name stays the same and a renamed mod only renames its folder. A folder never gets the name of one that is there, even if two mods swap theirs, because their files must not mix. If a program has the folder open, it keeps its old name until that works. The file can be lost.
- A path with more than 259 characters is left out, because Explorer could not open or delete it. Nothing is made through a link that somebody put in the way.
- Deleting a version lists its links in the staging folder first, like its blobs, and deletes only what is still the same file. What the user added stays there, and **Move library** takes it along. The links themselves are left out of a move, unless the whole folder only gets a new name.
- A drive without hard links has neither folder.

### Settings of the library

`Backups.tsx` has the list of copies for Settings and for the screen of a library that does not open. If it does not have the deployed profile, files are in the folder without one (`hasFiles`), and **Purge** has to work anyway. `BringOver.tsx` imports from Mod Organizer 2 and Vortex. Another import after a stop skips the mods that are there already. The library cannot say whether the detailed log is on, so `Settings.tsx` remembers it until Atrium closes.

## Nexus Mods

This is a test version for a personal API key. Signing in through the browser comes later. Nexus Mods first has to register Atrium for that.

`src-tauri/src/nexus.rs` makes the requests for Browse and the account, and `crates/online` those for downloads, updates, endorsing and tracking. Pictures are the only others. The page only sends numbers and filters, never an address. The lists, details and files come from the [v2 GraphQL API](https://graphql.nexusmods.com/), which needs no key, so none is sent. That API is unfinished and any field can be missing. The account and the download links come from the v1 API with the key in a header. Every request names Atrium and its version, as the [acceptable use policy](https://help.nexusmods.com/article/114-api-acceptable-use-policy) asks. After HTTP 429, Atrium asks nothing until the time in the headers.

- The key goes from the page to the desktop once. `keyring` 4.2.0 stores it in the Windows Credential Manager or the macOS Keychain. It has no `Debug`, and messages about failures are fixed texts, because those of the HTTP client can contain addresses. Requests with the key follow no redirect.
- `ureq` 3.6.1 with rustls makes the requests. These two are the only new direct packages.
- A download goes into the folder `downloads` of the library as a `part` file and gets its name once its size is right. The size is checked, and the MD5 if Nexus Mods lists one. A file that arrives damaged is fetched once more. Without a connection, a download stays `running` with `OFFLINE` as its error and tries again for about an hour, so that a collection survives a night with a short outage. The row says Retrying then. The same goes for a server that is down or overloaded (`SERVER_DOWN`: 429 without limits, 502 to 504, and 520 and up of Cloudflare). Other passing errors get three tries. The ZIP then goes through `offer`, as one from the file dialog does, and is deleted after the import. Five run at once unless `limit.json` in that folder says otherwise (`atOnce`, 1 to 10).
- A file with more than 16 MB left comes over four connections, as in Vortex (`pieces.rs` in `crates/online`). Each of them fetches pieces of 4 MB, at most six are in memory, and they are written in their order, so that a pause, a restart and the checksums work as with one. With a limit for each connection, 200 MB from a test server took 10.5 seconds instead of 40.8. One connection has to do for a free account, whose speed Nexus Mods limits, for a server without ranges or a date or tag of the file, and after one that refuses a piece or breaks off three times. A connection that is away for a while does not count, and a new address begins from the start. A pause does not wait for a server that sends nothing.
- Pictures load in the page. The CSP allows `staticdelivery.nexusmods.com`, `images.nexusmods.com` and `media.nexusmods.com` for that and nothing else. Descriptions are turned into plain text by `plain` in `ui/features/format.ts`. The API has one picture per mod and no list of the others on its page. Browse takes more from the description (`pictures` in the same file, at most 12), and `Gallery.tsx` measures them to leave out headlines, banners and buttons. Those on other websites, such as Imgur, stay away.
- Newer files have no name in the API, only a place on the server and a kind. `ModFile::filename` gives them one in the style of the older files, such as `SkyUI-12604-6-11-1778020881.zip`. Some files from August 2026 have no kind either, so their names have no ending. They can still be installed: the v1 API gives the download its real name, and `offer` refuses what is not an archive.
- Database migration 7 (`nexus.sql`) adds the numbers of the mod and the file on Nexus Mods to an archive. A download stores them with the import. Older imports have none, so `nexusId` and `isFile` in `ui/features/format.ts` read them from the name of the ZIP. An older Atrium cannot open a library after this migration.
- **Not in library** leaves the mods out in `mods` of `nexus.rs`, with pages of 80, the most that Nexus Mods sends. It took Nexus Mods 4 seconds to leave out 1,000 mods itself, and 17 for 3,000. `next` says where the next page begins.
- **In library** and **Update** in Browse come from these numbers and the version. **Update** only shows for plain version numbers.
- `useNexus` in `ui/features/nexus.ts` holds the downloads for all pages. The list only comes with the event `nexus-downloads`, since an answer can be older than the last event. `nexus-work` says how far a download is, and only the row that shows it listens.
- `ui/features/DownloadsPage.tsx` is the page. `log.json` in the folder of the downloads keeps the last 500 downloads whose file is gone, with their numbers, version, size, day and result, but no link. A failed one keeps its reason in the `details.json` of its folder. `speed.rs` counts the bytes of the last 300 seconds in memory, and the page asks for them with `nexus_speed` once a second.
- A complete download arrives as a `zip-drop`. `know` finds it by its file name and adds its page, its file and the mod that it updates.
- `install` in `useNexus` gathers what a mod requires and what that requires, and downloads whatever is needed first. It leaves out what the library has and turns that on, and SKSE if the game folder has it. Where one of several is enough, it takes the one that the person picked on the page, then one that is on, then the recommended one. Without any of these, a mod that somebody installs opens its page first, and one further down ends in a notice. `walk` leads a free account through the pages, in a window of Atrium (see Windows for websites) or in the browser. `Quick` in `Downloads.tsx` is the install button for a mod by its page.
- `Imports.tsx` installs archives one after another. `detailsOf` chooses the name, so that files of different mods never become versions of one mod. A version number that the mod has already gets a number, such as `1 (2)`.
- `online` in `ui/main.tsx` decides which calls wait for the library. Pausing and the like start at once and only hold up the calls after them, because each answer reads the pages of all versions.
- `updatesOf` picks the mods with something newer from the last check. Only the newest version of a mod counts, and not if the library has the newer file already.
- `Versions.tsx` is the list of versions in Library and Mods. `lineUp` picks the files on Nexus Mods that replace the ones in the library: those with the same `groupId`, and those with the same name apart from the version, because authors often upload a version without saying what it replaces. Two groups that both have a current file stay two mods. Archived files count as older versions, and removed ones are left out because nobody can download them. Everything else on the page is under **Other files on its page**, which is open if no file surely replaces the one in the library. Atrium asks when a mod is opened, never for a whole list, and `remember` in `ui/features/nexus.ts` keeps an answer for ten minutes.
- Adult mods are shown by default. The switch in Settings is kept in the page, like the theme. It is sent with every list, and it also hides the pictures in the Library.

`src-tauri/src/nexus/tests.rs` runs against a small local server. `cargo test -p atrium -- --ignored` asks the real Nexus Mods, without a key, whether it still has the fields. Nobody has tried a real key or Windows yet.

### Windows for websites

`src-tauri/src/sites.rs` opens a website in a window of its own, for the sites that the user adds and for the files of a free account on Nexus Mods. Only the window `main` has commands: `may_ask` refuses every other label before the capability does. Tauri puts its own small scripts into each page, which nothing can turn off, but they get no answer.

- `way` decides about each address. Only https opens, and `nxm:` only on Nexus Mods, where it goes to the code for links from Windows. An address cannot say whether it is a download, so another host may begin to load. If that is a page, `Place::leave` goes back and opens it in the browser. A page that leads away three times in ten seconds closes.
- A pop-up with a size, such as one to sign in, shares the sign-in and the rules, but may go to other hosts. On a Mac it stays open if its page closes itself.
- The title is the host and never the title of the page.
- All of these windows share the folder `sites` in the local data of the app. It is no part of the library, a backup or an export. On a Mac, WebKit keeps the data itself. Windows checks downloads with SmartScreen, which wry turns off by default (`ARGUMENTS`).
- `Downloads::catch` lists a download before the browser writes it, and `caught` looks at the contents afterwards. The framework reports no progress, so `measure` looks at the size of the file twice a second. It cannot stop one either. On Windows, `webview2.rs` asks WebView2 for the size of each file and stops one that is cancelled, through `webview2-com`. On a Mac, only Nexus Mods says how large a file will be, and a cancelled download is dropped once the browser is done. A file of Nexus Mods keeps its numbers if its name is the one that was asked for (`EXPECTED`). Any other file is like one from a website.
- `src-tauri/src/progress.rs` shows what the downloads of a window do, on a card in its lower right corner and on its button in the taskbar. The card is a window of its own with `progress.html`, since nothing of Atrium belongs into the page of a site. It has no commands: Atrium draws it with `eval`, and its one link, `/hide`, closes it. It is created visible and never shown later, because Windows would give it the focus then.
- `src-tauri/src/bar.rs` is the bar above the website, on Windows only. It is a window with `WS_CHILD` inside the window of the site (`parent_raw`), so it moves along with it, and `set_bounds` leaves the rest to the website. wry gives the website the whole window again after each change of size, so `moved` runs after that. In full screen, for a video, the bar has no room at all. Tauri has two pages in one window only with its feature `unstable`. That one also changes how every other window of Atrium holds its page, so it stays off. Without the bar, the website has all the room and the keys still work.
- The bar has no commands either. Atrium draws it with `eval`, and its buttons are addresses that never open (`pressed`). `follow` in `webview2.rs` tells it where the page is, whether it loads and whether it could be reached. A click while a page loads ends that one with an event of its own, so only the end of the newest `NavigationId` counts. The keys and the side buttons of a mouse are those of WebView2 itself. `Place::leave` goes back in the history instead of opening the last page again, or **Back** would lead to the other site and open it in the browser once more.
- Never log a full address, since it can have a key in it. `bare` takes the query off.
- The list of sites is kept in the page, like the theme (`ui/sites.ts`).

No test opens a real window. To try the whole app with its four tools on a Mac, use `node tools/together/mac.mjs start`: it builds it with another `identifier`, starts it with its own `HOME` and a made-up world, and can press, read and take pictures. How is at the top of that file. Whoever opens a window, a browser tab or a server closes it as soon as the check is done, at the latest before the turn ends. That window also closes by itself after ten minutes without use.

## Load order

`crates/storage/src/plugins.rs` works out which plugins Skyrim would load for a profile, in which order, and what they need. The Plugins page asks the desktop command `plugins`. It takes the number of the last check, the saved profile and, to save, the complete new order. It returns every plugin with its place, masters, missing masters and problem.

`profiles/<id>/plugins/plugins.txt` is the only place that keeps an order. An imported list counts right away, a clone starts with a copy, and the database needs no new table. Atrium writes the file only when an order is saved, through a temporary file that then replaces it. Checks leave the file alone, because an import refuses to replace a list with other contents. The file can therefore be older than the order that Atrium works with, and an export contains the last saved order.

### Rules

- Plugins are the winning files at the top of Data and the files in the selected game folder. Without a real game folder, the five official files count as present.
- The official files and those listed in `Skyrim.ccc` come first and are always on. The list leaves them out, as the game does.
- Master files come next, then all others, each in their saved order. A plugin without a place goes last, in the order of the mods. If something that a plugin needs would load after it, it moves right before the plugin.
- A new plugin from a mod is on. One that is only in the game folder is off. Whatever an enabled plugin needs is always on, so a master is either there or missing, but never just turned off.
- A plugin that is gone keeps its line, so a mod that is disabled for a while gets its place back.
- Skyrim loads up to 254 regular and 4,096 light plugins. The launch check blocks if an enabled plugin is over that limit, damaged or missing a master. It names the file.
- Masters and flags come from the first record of each file. The reader stops at 16 MiB and trusts no length in the file. Nothing in a plugin runs.

### Limits

Atrium does not read or write the list in the live game settings, so none of this changes the game yet. A later step that does must write the order that Atrium works with, not copy the file. `loadorder.txt` is stored but not read.

Skyrim reads plugins.txt in the Windows-1252 encoding on Western systems, and so does Atrium. If a name does not fit into it, Atrium saves the whole list as UTF-8. That keeps the order in Atrium, but Skyrim may not find those plugins. The names of masters inside a plugin are read the same way, so a master named in another alphabet can show up as missing.

Every call reads the first record of all plugins again. In a release build on macOS that takes up to 0.2 s for 2,000 plugins.

### Reference notes

- [libloadorder](https://github.com/Ortham/libloadorder/tree/bfe51dab94ef53baceecccf2c048fe083404fd00/src), GPL v3: `load_order/asterisk_based.rs`, `load_order/mutable.rs` and `game_settings.rs`. It keeps order and state in plugins.txt, puts the official files and `Skyrim.ccc` first and moves a plugin up if a master file needs it. It refuses to save names outside Windows-1252. Atrium also moves the masters of ordinary plugins, and saves such names in a way that only Atrium is sure to read.
- [esplugin](https://github.com/Ortham/esplugin/tree/407b3e3a19869f6736f8e2196122e9637ad8ec6a/src), GPL v3: `plugin.rs`, `record.rs` and `subrecord.rs` for the layout of the first record, its flags and long fields. Atrium reads nothing after that record.
- MO2 at commit [4ba22f0](https://github.com/ModOrganizer2/modorganizer/blob/4ba22f0d8b6f9e08e44008b8395cd774551b4ebe/src/pluginlist.cpp), GPL v3 or later: `pluginlist.cpp`. It shows places as `05` or `FE:01A` and counts a master that is turned off as missing. Atrium turns it on instead.
- [MO2 Bethesda plugins](https://github.com/ModOrganizer2/modorganizer-game_bethesda/tree/a6a23403134afe08645aa97d6d376aab9d2ba861/src), upstream licence unconfirmed: `creationgameplugins.cpp` and `gameskyrimse.cpp`. It leaves plugins that are not in the list off. Atrium does so only for files that no mod supplies.
- No upstream source code was copied.

## Installer choices

Many Skyrim mods bring a FOMOD installer along. Its file `fomod/ModuleConfig.xml` lists pages of options and says which files each option copies to where. `crates/storage/src/installer.rs` reads that one file and follows the rules itself. It never runs anything from a mod. Older installers can be a script (`fomod/script.cs`). The pages hear about those with `SCRIPTED_INSTALLER`, and Atrium then places the files by their folders.

`Imports.tsx` opens the pages of an installer with these desktop commands. Any other mod installs without a question.

| Command           | Takes                                 | Returns                                                                                                |
| ----------------- | ------------------------------------- | ------------------------------------------------------------------------------------------------------ |
| `open_installer`  | Token of a ZIP, saved profile         | The pages with everything that the mod and the profile suggest, or null if the ZIP has no installer    |
| `installer_pages` | Token, choices                        | The pages after these choices                                                                          |
| `installer_image` | Token, key of an image from the pages | The bytes of the image. Show them as a `data:` URL, because the content security policy blocks `blob:` |
| `close_installer` | Token                                 | Nothing. Ends the reading of pictures once nobody looks at the pages                                   |
| `import_zip`      | Token, name and version, choices      | The new version. Without choices it takes what the installer suggests                                  |

In most archives, a picture can only be read by unpacking everything before it. So the first one that the pages ask for starts one thread that reads all pictures of the installer in one go, into a folder like that of an installer that comes last. The pages ask for four at a time and work without them. The thread ends when the pages close, the archive is gone or its import starts. A ZIP gives each picture on its own.

A choice is a page, a group and all options of the group that are on. The page sends every group that the person changed and nothing else. `ready` says whether an import would accept the choices. `unmet` names what the mod asks for and the profile does not have. `missing` lists sources that the ZIP does not have. An installer stays open until its ZIP is imported or a running import is cancelled. That of a skipped ZIP stays in memory until Atrium closes.

### Rules

- After every choice, all pages are worked out again from the start. A choice counts for whatever comes after it, also on its own page. Options on a page that is not shown are off.
- A group that nobody touched has the recommended options on. If it needs an option and none is recommended, it starts with the first usable one. A choice that something else has ruled out since then no longer counts.
- Steps, groups and options are sorted by name, unless the list says something else.
- Of two files for the same place, the one with the higher priority counts, then the later one in the document. `alwaysInstall` copies a file even if its option is off. `installIfUsable` does the same unless the option cannot be used.
- Conditions ask the saved profile. A plugin is on, off or missing in its load order. Any other file is there if a mod or the game folder has it. If Atrium does not know the version of Skyrim, conditions on it hold. Versions of SKSE and of mod managers always count as met.
- What the mod as a whole asks for is only a warning, since a version in the library does not belong to one profile.
- Destinations get the same checks as names in a ZIP. A `Data` folder at the start is left out.
- The import reads the installer again from its own copy of the ZIP. If anything differs from what the pages showed, it fails with `CHANGED_ZIP`.

### Suggestions

`crates/storage/src/installer/suggest.rs` compares the options with the mods that are on in the saved profile. Each option gets two lists for the page. `fits` has the names of mods that it goes with, which is the reason to suggest it. `lacks` has files that it goes with and that are not on in the profile. Without a profile, both are empty.

| Sign                                                                        | What Atrium does with it                                                                                                                         |
| --------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------ |
| A plugin of the option needs a plugin of another mod                        | The option was made for that mod, so it starts turned on. If the needed plugin is missing, it goes into `lacks` and the option is not suggested. |
| The installer recommends the option, or allows it, only with a certain file | The mod with that file goes into `fits`, or the file into `lacks`. What is on was up to the installer already.                                   |
| The name of the option contains the name of a mod                           | The mod goes into `fits`. That alone turns nothing on, unless one option has to be on anyway.                                                    |

- What the installer requires or recommends always stays on, also if the option lacks something. The other mod could simply be imported later.
- In a group that allows several options, those that were made for a mod are on next to the recommended ones. If only one option can be on, a recommended one counts first, then the one that was made for the most mods. If one has to be on and there is neither, one that names a mod goes before the first one, and one that lacks something goes last.
- A choice by the person always replaces the suggestions for its group.
- Files that are copied because of a flag count for the option that sets it, as long as the copying depends on that flag alone.
- What all files of the mod need says nothing about a single option. That goes for plugins that a required file needs, for plugins that more than half of the options with plugins need, and for mods that the name of the installer contains. The ZIP's own plugins do not count either.
- Names are compared without case, spaces, versions and editions such as SE. Only the part before the first dash or bracket counts, together with short forms such as SMIM in brackets and initials such as USSEP. A single word also needs its capital letter, so “full experience” is not the mod Experience. A name with fewer than four letters has to be written the same. Names made up of words such as Main, Patch or Textures never count, and neither does an option with a word like No or Without.

### Several versions of one ZIP

Migration 6 lifts the limit of one version for each ZIP. SQLite cannot remove that limit from a table, so the migration copies the table. The library opens with foreign keys turned off for that and turns them on afterwards. Otherwise dropping the old table would delete every file list.

The ID of such a version comes from the digest of the ZIP and the list of its files with their sources. The same files are therefore the same version, whichever choices led to them. Versions share the ZIP and equal files, and removing one keeps what another uses.

### Limits

No page shows the stored choices yet, so an update of the mod starts with the suggestions again. If an archive has several installers at the same depth, it counts as having none.

Suggestions do not say when the mod as a whole needs something that is missing. The launch check names such a plugin after the import. They do not read descriptions, compare versions of mods or know which options exclude each other in a group that allows several. An installer that copies more than 1,000,000 files over all its options, or has more than 16 MiB of plugin headers, gets suggestions from names and conditions only.

The installer file can have 8 MiB and 64 levels, in UTF-8, UTF-16 or Windows-1252. An installer can copy up to 1,000,000 files, of which 500,000 may remain. Images can have 16 MiB and must be PNG, JPEG, GIF or BMP. In a release build on macOS, an installer with 500 options and 49,500 files opens in 0.25 s, and a choice takes up to 0.06 s. Suggestions for 500 options with a plugin each and a profile with 400 mods add about 0.03 s to opening.

### Reference notes

- [MO2 FOMOD installer](https://github.com/ModOrganizer2/modorganizer-installer_fomod/tree/7c3995682134a63b5040b7865b88a3749b056d68/src), GPL v3 or later: `fomodinstallerdialog.cpp`, `installerfomod.cpp` and `xmlreader.cpp`. It sorts all files by priority and then by their place in the document. Atrium does the same. MO2 lets options depend on earlier pages only, ignores `alwaysInstall` and `installIfUsable`, and stops if the mod asks for something that is missing.
- [Vortex FOMOD installer](https://github.com/Nexus-Mods/fomod-installer/tree/af3c8355b2e22f1c7c4272c8eb3cb928ccb5f8c1), GPL v3: `XmlScriptInstaller.cs`, `XmlScriptExecutor.cs`, its parsers and conditions, and the schema `XmlScript5.0.xsd`. Options react to choices on their own page, and files can come along without their option. Atrium does both. Vortex compares priorities separately for required files, options and conditional files.
- 180 public `ModuleConfig.xml` files on GitHub, read in memory to see what real installers use. One was not valid XML. A second version of the rules in Python agreed with Atrium on the other 179, with made-up files, profiles and choices: 13,437 sets of pages and 2,079 imports. It agreed again after suggestions were added to both, with made-up plugins and mod lists: 17,916 sets of pages and 2,775 imports.
- The same files show how authors use other mods. Of 536 conditions on files, 463 turn an optional option into a recommended one if a plugin is on. Atrium therefore turns on what was made for a mod of the profile. Matching the option names with 212 names, most of them of well-known mods, led to the rules for names.
- No upstream source code was copied.

## Log

`crates/storage/src/log.rs` keeps what Atrium did, and `src-tauri/src/logs.rs` writes it down as the commands finish: the start, imports, changes to profiles, deployments, purges, recoveries, started programs and every failure that a command returns. The Logs page asks the desktop command `logs` whenever the event `log` tells of a new line.

`logs` takes `level`, `source`, `text` and `before`, all optional. It returns up to 200 entries, newest first, and `next`. Send that as `before` with the same filters to get the page after it. It is null on the last one. `text` looks in the message and in the name of the profile, regardless of case.

The entries are lines of JSON in `atrium.log`, in the folder that the system has for logs: `%LOCALAPPDATA%\studio.apotheotic.atrium\logs` on Windows and `~/Library/Logs/studio.apotheotic.atrium` on a Mac. The database would have needed a migration, and each entry would have waited for whatever has it locked. A library that does not open could not be in the log either.

### Rules

- Once `atrium.log` has 512 KB, it replaces `atrium.old.log`, so the log never takes more than 1 MB. A message ends after 1,000 characters.
- If the log cannot be written, the entry is lost and nothing else happens.
- An entry takes its message from Atrium's own sentences only, never from an address or the text of a foreign error, since those can contain keys. The user's home folder becomes `~`.
- Cancelled tasks, a busy library and outdated requests are warnings. Every other failure is an error.
- The desktop remembers the names of profiles from the last answers, so that no entry has to ask the library. A failed recovery after a restart therefore has no profile.

### Limits

Choosing folders, adding or removing tools, removing versions, exports and bookmarks only appear if they fail. Two Atrium windows share the log. If both fill it at the same moment, the older file can be lost. The log has not been tried in the app on Windows.

## Backend

Everything below is built and tested on a Mac. What still has no page is listed below. The tests also pass on Windows, but nobody has tried the app itself there. The commands that the pages used before keep their names and shapes.

| Crate            | What it does                                                                                               |
| ---------------- | ---------------------------------------------------------------------------------------------------------- |
| `crates/storage` | The library, profiles, deployment, installers, the record of events, and `requests.rs` for the page        |
| `crates/loot`    | LOOT's sorting and advice through `libloot`. LOOT only reads, and its order counts once `plugins` saves it |
| `crates/online`  | Nexus Mods downloads, links, updates and collections, the newest list for LOOT, and issues on GitHub       |
| `crates/run`     | Starts a program, follows it until the game or tool has really ended, and says how it ended                |
| `crates/scan`    | Lists the game folder, compares two lists, and reads what Steam says about its files                       |
| `crates/traces`  | Reads logs of Skyrim, SKSE, crash loggers, Windows and tools. It opens no files itself                     |
| `tools`          | The programs behind four tools of Atrium and their parts for the game, see [its README](tools/README.md)   |

### Commands without a page

`request` takes one tagged request and answers with its result. Each one is described where it is defined, in `crates/storage/src/requests.rs`. Slow ones send `request-progress` and stop with `cancel_request`.

| Purpose       | Requests                   |
| ------------- | -------------------------- |
| Keeping order | `contents`, `ignoreUpdate` |

| Command           | What it does                                                       |
| ----------------- | ------------------------------------------------------------------ |
| `inspect_package` | Everything about an archive that was picked, before it is imported |

Events are `run`, `collected`, `nexus-downloads` and `nexus-work`, next to the ones that the pages use already.

### Database

Migration 7 adds the Nexus Mods file of an archive. Migration 8 adds everything here and moves that file into `nexus_files`, which also keeps the last look for an update. Migration 9 adds what mods need. Migration 10 adds `kept_settings`, migration 11 `collection_installs`, and migration 12 `pages`, the page of a website that an archive came from. **An older Atrium cannot open the library afterwards.** Atrium copies the catalogue to `skyrim-se.backups` first, keeps a copy of each of the last seven days with changes, and can put one back. A copy holds no mods.

A folder does not go back in time with the catalogue. So the tables about files outside the library (`OUTSIDE` in `backups.rs`) always come from the present catalogue when a backup comes back: what is deployed, the originals, a deployment that did not end, the settings of Skyrim from before, and the settings of plugins that each profile keeps. They are also in `skyrim-se.deployed` next to it, for a catalogue that is damaged or gone. Atrium writes that file before a deployment moves its first file and before it first replaces a settings file, and again afterwards. A table that an older record does not have yet stays empty. **A new table of this kind belongs in that list, and a new command that replaces files has to call `backups::note` first. A migration that changes one of these tables has to bring an older record up to date too.** If neither can be read, the backup decides. The replaced files are then still in `backups` of the library, but nothing says where they belong.

### Record of events

`skyrim-se.events.sqlite3` is a database of its own, so a damaged record never affects a mod. An event is written before its work starts, so one without an end was cut short. It keeps:

- every file that a deployment, a purge, Skyrim or a tool added, changed or removed, with its size, checksum and mod, and what happened to that file before;
- every saved state of a profile, so that two moments can be compared and an older one restored;
- every run of Skyrim or a tool: how it ended, crash logs with the likely cause, changed settings and what changed since the last good run.

Records stay for 180 days and checksums for 90. The record takes at most 400 MB.

`log.rs` and `logs.rs` are two logs on purpose. `log.rs` has sentences for the Logs page. `logs.rs` has every failure with its code and how long the work took, in `atrium.log` next to the library, up to 8 MB before it starts a new file. Lines with a number such as `#12` belong to that event. `detailedLog` adds every step until Atrium quits. A report for somebody who helps leaves out names, folders, keys and saves. The user sees each part before it is saved, and Atrium sends it nowhere.

### Solved problems

`solved.rs` writes a file for each crash and each entry of the page Problems that the user solved, for a knowledge base. It is off until somebody turns it on in Settings, App, and only looks at what goes wrong from then on. `solved.json` beside the catalogue has what is still open, so a restart loses nothing. Losing that file only turns it off.

- **When a crash is over.** The same crash is the same module and error, or else the same end of a run. It is over after as many good runs in the same profile as make luck unlikely: three divided by the share of runs that crashed, so three if every one did and nine if one in three did. Good runs are those of the record, so a very short one does not count unless the user says that it was good. Something must have changed since the last bad run.
- **When an entry is over.** The check no longer finds it, and the profile, the game or its settings changed. An entry that was there for less than a minute does not count, nor one that only says that a tool should run. If all that happened is that something was turned off, there is only a file if Atrium suggests that itself, and the file says that nothing was repaired.
- **What Atrium solved gets no file.** The page sends `helped` before a button of Problems does something. `leads` in `fixes.ts` marks the buttons that only open a page. What changes in the hour after such a press counts as Atrium's. Copies of a profile from **Find a broken mod** are left out.
- **If a crash comes back,** a file says that the solution did not hold. If it comes back because the user undid the solution, the file says that this confirms it.

The files are in the folder `solved` beside the catalogue, `<date> <ID>.md`, written under another name first:

```
# Solved: Skyrim crashed in oak.dll

- ID: 0123456789ab
- Kind, Place, Error, Exit code, SKSE says, Files: what is known
- Skyrim, SKSE, Atrium: versions
- Bad runs, Good runs since, Found: numbers and dates
- Certainty: likely with one change, unconfirmed with several, confirmed if undoing it brought the crash back
- Earlier solution: the ID of the file before, if there is one

## What Atrium said
## What solved it
## Note
```

The title starts with `Solved:`, `Not solved:` or `Confirmed:`. The solution lists mods with version and Nexus number, plugins, order, settings, files and versions of the game, and tools that ran. `Cleaner` takes out names, folders, keys and characters, and a line that still has a path is left out.

`crates/online/src/issues.rs` sends each file as an issue with the label `finding` to a repository on GitHub, and `src-tauri/src/solved.rs` looks once a minute whether one waits. The user enters the repository and a fine-grained token that may only read and write its issues. Both are together in the password store of the system, and in no file, log or message. A file is cleaned again before it goes, and stays if something private is left. It is deleted once GitHub answers 201 with a number. Before anything is sent, Atrium looks for the ID in the newest hundred issues, so an answer that got lost makes no second one. A wrong token, a missing repository or one without issues stops it until the user does something. Limits, errors of the server and a missing connection wait, longer each time. Turning it off stops both the notes and the sending, and leaves the files that wait.

### Archives and installers

`unpack.rs` reads ZIP, 7z, RAR, and self-extracting EXE files with a 7z or RAR in them. Of 7,433 files from 1,342 random mods for Skyrim SE on Nexus Mods, 61% were 7z, 20% ZIP, 16% RAR and one an EXE. The rest were recent uploads, which get their ending from another field. For an EXE, Atrium finds the end of the program in its header, takes the archive behind it and keeps only that. Atrium has no RAR code of its own, because the licence of UnRAR does not fit. It has 7-Zip, or else the `tar` of the system, unpack a RAR into an `open-` folder in the staging area, and compares every size and checksum with the headers that it reads itself. The import then moves the files from there, so nothing is written twice. The `tar` of Windows skips a file whose name has letters that the language of Windows cannot write. Atrium then has it unpack a copy of the RAR in which such names are numbers, and gives the files their own names afterwards. A ZIP or 7z with PPMd, LZMA, Deflate64 or Zstandard goes the same way if Atrium cannot read it itself. An encrypted or split archive is refused, and so is a program without an archive, such as an installer.

No archive or file is too large, as long as the drive has space: Nexus Mods has announced a limit of 5 GB, but lists files of 11.6 GB. An archive can have up to 500,000 files. ZIP64 works if its two end records agree. About 1% of the sample had 4 GB or more. `cargo test -p atrium-storage --release -- --ignored` imports a ZIP and a 7z of 4.5 GB and mods with very many files. It needs 14 GB of space.

Before the import, `Package::open` reads the archive once for its checksum, unpacks what it needs of the installer, and then the plugins if that takes no more than 256 MB. In a solid 7z archive, everything before those files has to be unpacked too, so the corner of the window shows how far that is. Cancelling there ends the reading. If that is at least half of the archive, or another program has to unpack it, all files go into a folder in the library's staging area, and the import takes them from there. The pictures of the installer come from there too. The folder has a file in it that stays locked until the import ends, so the next start knows what a killed Atrium left behind. On one thread, a 7z archive of 0.5 GB with 1 GB in it took 60 seconds to read in a debug build, 19 with the settings under `profile.dev.package` in `Cargo.toml`, and 17 in a release build. Optimizing all packages instead would quadruple the work of building the tests.

Up to eight threads unpack an archive: the files of a ZIP, the blocks of a 7z, and the pieces of a block. 7-Zip packs a large block with LZMA2 in pieces that do not need each other, and `unpack/pieces.rs` finds them. `sevenz-rust2` would unpack them side by side only without a limit on the memory, so it gets each piece as a small archive of its own, and `unpack/pool.rs` gives it the memory for that. All archives that are being unpacked share this pool. It has at most 1.5 GB and never more than half of what is free, and one of them always goes on, even without any of it. A solid 7z archive with 1 GB in it then takes 4 seconds instead of 16 on a Mac with a release build. A block with a filter for programs, with the older LZMA or in one piece still needs one thread for all of it.

Several archives are unpacked at once, up to five and fewer on a small computer, but the library takes them one after another. `prepare_import` has the first archive of the queue and the next four unpacked into folders of their own in the staging area, which needs no lock. It also makes the library's copy of the archive there. The import then only moves the files, each of them once, in the order of the queue, so the order of the mods does not depend on which one is ready first. An archive with an installer that lets the user choose is only opened and copied ahead, unless reading it took unpacking everything anyway. Mods of a collection do the same as they arrive. Every archive has a `turn`, and the lowest gets memory and threads before the others, also while it goes on with too few of them. On Windows, the threads of the others have a lower priority, since a first archive with a single thread would share the processor with all of them otherwise. `unpack/room.rs` counts what all of them still have to write, so that two do not rely on the same free space. One that does not fit is unpacked by its import instead. On a Mac with a release build, five mods of 150 MB that need one thread each took 2 seconds instead of 8.4. The import after that takes 0.1 seconds for a mod of 600 MB instead of 0.6, and 0.7 for one with 6,000 files instead of 1.8.

The library keeps a copy of every archive. Its SHA-256 is its name there, and Nexus Mods knows it by its MD5. A download computes both while it arrives and keeps them in `details.json`, any other archive gets the SHA-256 when it is opened, and the import takes that if the file still has the same size and time. Files get a time in steps of 16 ms on Windows, so a file that is only just written is read again.

`installer.rs` replaces `fomod.rs`. `installer/wizard.rs` gives the pages the same answers as before. An archive without a usable installer now gets its files placed by their folders, so a wrapper folder disappears and files for the folder of `SkyrimSE.exe` go into `Root`. Several folders like `00 Core` become packages to choose from. The library remembers the choices.

### Moving and checking the library

`place.rs` tries three ways for **Move library**, the fastest first:

1. On the same drive, the folder only gets a new name, which takes no time. `<catalogue>.library-next` names the new place before that, and `settle` reads it at the next start, so Atrium finds the library if it ends between the new name and `<catalogue>.library-folder`.
2. Windows renames no folder with an open file in it. If that stays so, every file gets a link at the new place.
3. On another drive, or without links, every file is copied and read again there.

For 2 and 3 the files arrive in a folder `.atrium-library-…`, which gets its real name once all of them are there. Each file goes to its drive at once (`hand_over`), and one flush for all comes before the catalogue knows the new place. Only after that do the old files go. A flush after each file took most of the time before: 1.1 GB in 15,000 files needed three to four minutes on a Mac, and now 9 to 20 seconds. A move that was cancelled or failed deletes what it brought, and the next move to the same folder deletes what a killed one left. Atrium killed while the old files go leaves the rest of the old folder, which nothing uses any more. `library::lock` refuses the old place until Atrium starts again (`has_left`), so that nothing makes an empty library there.

**Check library files** (`verify` in `health.rs`) reads every byte of every file. Size and date never count as proof. A deployed file that is a link into the library is the same file, so it is read once and gets the same answer.

Both read several files at once (`at_once`), a copy up to four and a check up to eight. If one of the drives is a hard disk, or does not say what it is, it is one after another, because its head would only move back and forth. Windows knows this as the seek penalty of the drive, and the log says how many it was. The bar counts 256 KB for each file on top of its size, about what opening one costs, so that the time left is right for small files too. `useTask` computes that time in the page, for each stage and after three seconds.

### Starting programs

`crates/run` creates the process on Windows. Skyrim gets `SteamAppId`, so that Steam does not start its launcher instead. A tool that needs administrator rights goes through the question of Windows. Atrium never ends a program, and the game goes on when Atrium quits. After a restart, `rejoin` opens the same process again by its number and start time, so Windows still tells its exit code. If it ended in between, only Steam's log or a crash report may say how, and otherwise the run is unclear. Arguments of a tool are one text with `{game}`, `{data}`, `{plugins}`, `{output}` and `{backups}`. Shells cannot be tools.

A tool with `{output}` in its arguments writes into its own folder below `output` of the profile, such as `xlodgen_output`. What older versions left in `output` itself stays there. Once it ended well, the page asks for `captureOutput`, which makes a new version of the mod "Pandora Output", or of the same for another tool. It takes the files that this run wrote and those of the last version that are still there. What good runs before it wrote and the mod never got, such as after a full drive, comes along (`waiting` in `runs/capture.rs`). The mod keeps its place, and the same files again are no new version.

Only the last version of such a mod stays (`replaced.rs`). Once a run of a tool or a save in one of our windows is in the profile, `replace_made` notes all other versions of the same mod from the same tool in the table `replaced`. Each goes as soon as no profile, chosen file or collection has it, and the game no longer has its files: a deployment would otherwise copy them to `backups`, where they stay for ever. So it usually goes at the end of the next deployment (`remove_replaced`). What goes wrong there is only in the log. BodySlide and unknown programs can make a single file, so for all that are not in `COMPLETE` an old version also stays while it has a file that the newest lacks (`made_more`). What somebody took from a run by hand (`capture`), also from Skyrim, replaces nothing, since it can be a part.

What the user decided in one of our windows stays in that table as its `list`, the last 30 for each tool, so **Earlier** in NPC clothing and NPC looks still has all (`lists_of`). Going back to an older state of a profile makes a version with nothing but that list (`again`), and the update after the next deployment makes the same files of it as then. For other tools, the profile gets the version that is there, and a notice says so (`newer` of `Restored`).

TexGen and xLODGen start with an empty folder, because xLODGen skips every terrain texture that is there already, and TexGen leaves what it does not make any more. xLODGen makes one worldspace at a time, so files of the last version that a run did not write come from the library. Its folder is only emptied once the mod has all that good runs wrote there (`captured` in the details of a run). DynDOLOD keeps its folder, since an update of its output needs the old one.

Nobody waits for the rest of the record of such a run. `finish_run_telling` first looks only at the folder for the output and notes how the tool ended. The event `run` then has it as `finished`, and the look at the game, the settings and the logs follows. A deployment can go on beside that look, which lists the game again once the deployment is over. `openRuns` says with `awaited` that the output of a run is not in the record yet. Deploy and Launch wait for a tool that has ended until its output is in the profile (`outputs` in `App.tsx`), and stop if it cannot be kept.

Pandora ignores `--output` since 4.2, so `launcher/pandora.rs` writes the folders of the profile into its `Settings.json` before every start. If that fails, Pandora does not start, because it would write into the game. BodySlide only takes `--targetdir` together with an outfit to build, so `launcher/bodyslide.rs` does the same with its `Config.xml`. `launcher/nemesis.rs` writes the Data folder of the game into `nemesis.ini`, or Nemesis does not start. For tools without such a folder, **Make a mod** is under **Files** of their last run, which opens from the page Tools. The question about files that changed since the last deploy does the same with one press, for a plugin that SSEEdit cleaned.

Only the user adds tools. `offers` names the known tools that the open profile has in its mods, found by the name of the program: Pandora, FNIS, Nemesis, BodySlide and Outfit Studio. The page asks once for each kind and profile, keeps the answer in `atrium.asked`, and offers the rest under **Add tool**. `setUpTools` saves such a tool in `local_tools` as `{data}/` and its path in Data, which needs no new version of the database, and older versions show it as not found. `launcher/from_mods.rs` leaves it out of the list for profiles without the mod, and its name, arguments, pin and place wait there. It is `undeployed` until its program is in the game. A program that the user picked stays in the list when it is gone, because a drive can be missing for a while.

What the tools ask for, and where that is written:

- **Pandora**: a mod or a folder of its own, with a folder for its output. The game in its settings counts before the registry, and Atrium sets it. [README](https://github.com/Monitor221hz/Pandora-Behaviour-Engine-Plus/blob/main/README.md), `Pandora.Core/Paths/ApplicationPaths.cs`.
- **BodySlide and Outfit Studio**: a mod, started from the real Data folder of the game. [Installation and settings, command line](https://github.com/ousnius/BodySlide-and-Outfit-Studio/wiki). Only BodySlide has an output folder.
- **FNIS**: `RedirectFiles="…"` for its output. Users report that it takes the game from the registry and says “Bad installation” if that is another copy. Its source is not public, and no argument for the game is known, so Atrium cannot set it. Its own page does not open without a browser, so this is from [the FNIS plugin for MO2](https://github.com/ModOrganizer2/modorganizer-fnistool).
- **Nemesis**: `SkyrimDataDirectory` in the `nemesis.ini` beside it says which Data folder it reads and writes, without a check, and it saves the folder of each start there. Without that line it takes the game from the registry, then the folder above its own. If the result is not above its own folder, it stops with error 6010. That also happens if it cannot read the line, so a folder with letters that 0.84-beta does not know leads to no wrong copy. [Source](https://github.com/ShikyoKira/Project-New-Reign---Nemesis-Main), `src/nemesisinfo.cpp`, the same in 0.84-beta and later. `src/main.cpp` also has `-stage=` for another output folder, which Atrium does not use.
- **SSEEdit**: neither in Data nor in the folder of the game. Without `-B:`, its backups go to `Data\SSEEdit Backups`. Folders end with a backslash. It keeps its settings in AppData, for all versions. [Overview](https://tes5edit.github.io/docs/2-overview.html).
- **DynDOLOD and TexGen**: not in Program Files, the folders of the user, SteamApps, the game, Data or the folders of a mod manager, and the same goes for their output. [Installation](https://dyndolod.info/Installation-Instructions), [order](https://dyndolod.info/Generation-Instructions), [arguments](https://dyndolod.info/Help/Command-Line-Argument), [new versions](https://dyndolod.info/Updating), [files](https://dyndolod.info/Downloads).

#### Tools with a folder of their own

`launcher/programs.rs` sets up SSEEdit, and DynDOLOD with TexGen. It needs no new version of the database.

- `layout::program` recognises an archive by the names of its programs. It is a mod if it has an installer, a tool that works in Data, or anything else for Data.
- Such a version has an ID that begins with `tool-`. `replace_rows` leaves it out of every profile, so nothing deploys it. Its mod counts as there for the mods that require it.
- Setting up copies the files to `<base>/<name>/<version>`. The base is `Atrium Tools` at the top of the drive of the library, or in a folder that the user chose. `refusal` and `refused_here` know the places where these tools do not work. A copy is called `.atrium-…` until all of it is on the drive.
- `tools.json` in the library lists the folders that Atrium made, the digest of each file in them, and copies that are not complete. Without it, Atrium treats these folders like any other and never deletes one.
- `{backups}` is `<base>/SSEEdit/Backups`. The output is in `<base>/Output/<profile>`, and the run notes that folder as `outputs`. Neither is ever deleted, also not with the profile.
- A new version gets a new folder, and the tools in the list keep their name, place, pin and arguments. Presets of DynDOLOD that the user made come along. Its INI files do so only if the old and the new version ship the same one.
- `-p:`, `-m:` and `-t:` are left out. DynDOLOD then finds the plugins.txt and the INI files that the game uses, which are the ones of the deployed profile.
- `programs` says what a tool lacks. The runtimes are looked for in System32 and in `dotnet/shared`, or `dotnet/x64/shared` on ARM. Atrium only opens the page of Microsoft.
- The output of TexGen is turned off and deployed away before TexGen runs again. “Zip & Exit” leaves only a ZIP, and `captureOutput` then takes the files from it.
- A program of these kinds that the user added stays as it is, and nothing is asked about it.

### Real game folder

Deploying into Skyrim's own folder is built and switched off. Without the feature `game-folder`, `chooseGame` fails with `GAME_DISABLED`, and no profile hands its settings to the game. Turn it on only for tests with a copy of Skyrim that nobody needs:

```sh
npm run tauri -- build --debug --no-bundle --features game-folder
```

GitHub builds it for Windows in a run [with `game-folder`](#tests-and-builds-on-github). Its download is `atrium-only-for-tests-with-a-spare-copy-of-skyrim`, a folder with all tools. The one with `-optimized` at its end is a release build of the same, for measuring how fast Atrium is. It has no console. Both come from the job `test-build`, which runs beside the tests, so wait for `verify` before you rely on them. No page chooses Skyrim as the target yet, so call `chooseGame` in the console of the window: `__TAURI__.core.invoke('deployment', { request: { type: 'chooseGame' } })`.

A deployment then also places plugins, INI files and, if the profile has its own, saves. A copy of such a profile has its own too, and starts without any. What was there before comes back after a purge. Settings are compared one by one and load orders by plugin, so changes that the game made go into the profile.

### Version of Skyrim

**Version** in Settings changes between the newest version, 1.6.1170, 1.6.640 and 1.5.97. `launcher/steam.rs` has the numbers of their files at Steam and reads how far Steam is, and `launcher/change.rs` changes the files. **Download** starts `steam.exe +download_depot` with these numbers once for each of the three parts that is not there yet. The Steam that runs takes it over, so it downloads with the user's own login. Atrium never asks for it, and takes only the lines about these downloads from Steam's log. A part is complete if its number fits and nothing in the folder is newer than the line. It is on its way if Steam said that it began and still runs since then. The sizes in the log are those of the compressed files, so they say nothing about the folders. Steam gives the files their full size right away and takes the three parts at the same time, so the page only counts the complete ones. `RELEASES` has the total of a version once somebody measured a complete download.

The files that differ go into `new` in a folder next to the game, called like the game with `(kept by Atrium)` at its end. They are links if Steam downloaded them to the same drive, and copies otherwise. `change.json` there lists all of them before the first one moves. Each old file then moves into `old` and the new one into its place, always as a rename that replaces nothing. What is in the two folders shows how far each file got, so **Change back**, an error and a stop in between all use the same `undo`. Until that ran, Launch is blocked and every deployment into this folder fails with `VERSION_STOPPED`. If Atrium was killed while it deleted what is left after that, its next start goes on with it. The same goes for the download of Steam, unless Steam put something new there. A new download also deletes it first, because its files can be links to those of the game. Files that only the game has stay where they are. The replaced files stay until the user deletes them, and a second change goes back to them first, so they are always those of the first version.

- Nothing changes while mods are deployed into the game, Skyrim or a tool runs, or Steam runs. The three parts have to be complete, and `SkyrimSE.exe` in them has to have the version that was chosen.
- Only the edition from Steam can change, which Atrium knows by `steam_api64.dll`. Without the feature `game-folder` no version changes.
- `ContentCatalog.txt` of a newer version can crash an older one, so it moves away until the user changes back.
- `AutoUpdateBehavior` in Steam's manifest becomes 1 and the file read-only, so Steam updates Skyrim only when it starts it. Atrium writes no other value there. If the game is not in a library of Steam, nothing stops the updates.
- **Newest** gives Steam both back and opens `steam://validate/489830`, because after a change the manifest still names the newest version. Steam does not say when it is done. The page takes another version of `SkyrimSE.exe`, or a pause in the manifest after it was seen at work, and otherwise says that Steam is working.
- `checkVersion` uses the checks of `launcher/compat.rs` for a version that is not installed. It finds SKSE plugins, plugins with the header 1.71 and an SKSE that is a mod. It cannot know what else a mod needs.

### Packages

The project's owner approved these on 28 December 2026.

| Package                        | Why                                                     | Licence           |
| ------------------------------ | ------------------------------------------------------- | ----------------- |
| `libloot` 0.29.8               | LOOT's own sorting and conditions                       | GPL-3.0-or-later  |
| `sevenz-rust2` 0.30.0          | 7z archives                                             | Apache-2.0        |
| `bzip2` 0.6.1                  | The patches in collections                              | MIT or Apache-2.0 |
| `md-5` 0.11.0                  | Nexus Mods and collections name files by MD5            | MIT or Apache-2.0 |
| `tauri-plugin-single-instance` | A link from the website reaches the window that is open | MIT or Apache-2.0 |

`libloot` brings `esplugin` and `libloadorder`, both GPL-3.0. Atrium as a whole is therefore under GPL-3.0.

### Limits

- Collections: INI tweaks are not applied, and an export has no patches. No real collection has been downloaded and installed yet, and no real Vortex has been tried with them. The lists and details of real ones on Nexus Mods were read.
- `crates/online` was only tested with a server on the same computer. It only trusts public certificates, so a network that adds its own gets in the way.
- `learnNeeds` reads the requirements on the pages of Nexus Mods. Authors also list what only some people need, and the API has no field for that. `sort` in `needs/notes.rs` is the one place that goes by their names and notes, for the page in Browse and for Problems. It was checked against 2,415 entries of 1,728 pages, and its tests have the wording of real authors in several languages. Each one is needed, optional, unclear (`check`) or one of several that do the same job (`choice`, with the body or edition that it `fits`). Unclear ones are never installed unasked and never left out without a word: Browse shows **Check this one**, the notice after an install names them, and Problems has a hint. Problems never stop Skyrim because of any of this.
- `Store::bodies` finds the bodies in the library by their pages and by files that hardly any other mod has, not by names. `adviceOf` in `ui/features/advice.ts` recommends one of several by the bodies that are on in the open profile, by the version of Skyrim, or because the library has only one of them. If two bodies are on or none is, it recommends nothing, and the person picks. The page, `gather` in `useNexus` and `fixes.ts` all ask that function.
- Not planned: merging mods, automatic deployment other than for a launch, uploading reports and running scripts of mods.

### Reference notes

Read for behaviour and file formats. No upstream source code was copied. `crates/loot` includes the list of [loot/skyrimse](https://github.com/loot/skyrimse), which is in the public domain (CC0).

| Project and commit                                                                                                                                           | Licence          | What Atrium took from it                                                                                                        |
| ------------------------------------------------------------------------------------------------------------------------------------------------------------ | ---------------- | ------------------------------------------------------------------------------------------------------------------------------- |
| [libloot](https://github.com/loot/libloot) d0cda3f, [skyrimse](https://github.com/loot/skyrimse) 70a7ab1                                                     | GPL-3.0, CC0     | Used as they are, for sorting and advice                                                                                        |
| [LOOT](https://github.com/loot/loot) 9c1a2b4, node-loot                                                                                                      | GPL-3.0          | How to keep the user's rules apart from the list. node-loot is not needed next to libloot                                       |
| [Vortex](https://github.com/Nexus-Mods/Vortex) 2a983ac, vortex-api 6b9040d                                                                                   | GPL-3.0          | The format of collections, `vortex.deployment.json`, the questions about outside changes. Atrium loads no JavaScript extensions |
| [node-nexus-api](https://github.com/Nexus-Mods/node-nexus-api) f3f9728, api-docs.nexusmods.com                                                               | GPL-3.0          | Paths, limits and links of the API                                                                                              |
| [NexusMods.App](https://github.com/Nexus-Mods/NexusMods.App) 48284f3                                                                                         | GPL-3.0          | Undoing by recorded states                                                                                                      |
| [Nexus Mod Manager](https://github.com/Nexus-Mods/Nexus-Mod-Manager) 74d1e7f                                                                                 | GPL-2.0          | Cleaning up after a stopped install                                                                                             |
| [fomod-installer](https://github.com/Nexus-Mods/fomod-installer) af3c835, MO2's installers                                                                   | GPL-3.0          | Rules of FOMOD and BAIN installers                                                                                              |
| [MO2](https://github.com/ModOrganizer2/modorganizer) 4ba22f0, tool_inibakery 355cac9, [Root Builder](https://github.com/Kezyma/ModOrganizer-Plugins) 0e1eb14 | GPL-3.0-or-later | Import of an instance, settings per profile, files beside `SkyrimSE.exe`. MO2's virtual file system is left out                 |
| [node-turbowalk](https://github.com/Nexus-Mods/node-turbowalk) c8d9be0, node-wholocks 28da3bc                                                                | GPL-3.0          | Listing folders quickly and naming the program that holds a file                                                                |
| [node-gamebryo-savegames](https://github.com/Nexus-Mods/node-gamebryo-savegames) 9149445                                                                     | GPL-3.0          | The start of a save                                                                                                             |
| [Wrye Bash](https://github.com/wrye-bash/wrye-bash) 6b34d6b                                                                                                  | GPL-3.0          | BAIN packages and checks of plugins. Its Bashed Patch is left out                                                               |
| [xEdit](https://github.com/TES5Edit/TES5Edit) ae5fe20                                                                                                        | MPL-2.0          | Record headers, and the lines of its logs                                                                                       |
| [SKSE64](https://github.com/ianpatt/skse64) 8418fe7, [skyrim_decomp](https://github.com/Mudcrab-Team/skyrim_decomp) c68cf1b                                  | own terms, CC0   | What an SKSE plugin says about the versions of Skyrim that it fits                                                              |
| [Engine Fixes](https://github.com/aers/EngineFixesSkyrim64) b289e3d, [JContainers](https://github.com/SilverIce/JContainers) 98ca313                         | MIT              | Files that each needs beside the game, and their logs                                                                           |
| [Pandora](https://github.com/Monitor221hz/Pandora-Behaviour-Engine-Plus) 1f26bbc, [PGPatcher](https://github.com/hakasapl/PGPatcher) bde69bc                 | GPL-3.0          | When their output is out of date, and their logs                                                                                |
| [Tamriel](https://github.com/sjoygsh/Tamriel) 20d9d8e, [skyrim-ai-assistant-toolkit](https://github.com/WingedGuardian/skyrim-ai-assistant-toolkit) bb29790  | MIT              | Which mistakes in a setup are worth a check                                                                                     |
| [Reloaded-II](https://github.com/Reloaded-Project/Reloaded-II) b681668                                                                                       | GPL-3.0          | Following a started program                                                                                                     |
| [SteamKit](https://github.com/SteamRE/SteamKit) 3fd5b41                                                                                                      | LGPL-2.1         | The format of Steam's list of files                                                                                             |
| [JackifyGameDowngrader](https://github.com/Omni-guides/JackifyGameDowngrader) 570efdc                                                                        | GPL-3.0          | The numbers of the files of 1.6.1170, 1.6.640 and 1.5.97 at Steam, from `games/skyrim_se.json`                                  |
| [Crash Logger](https://github.com/alandtse/CrashLoggerSSE) 170c98c                                                                                           | MIT              | The format of crash logs                                                                                                        |
| [Keyword Item Distributor](https://github.com/powerof3/Keyword-Item-Distributor) 16c4da4, [CLibUtil](https://github.com/powerof3/CLibUtil)                   | GPL-3.0, MIT     | Which version looks for its settings files where, also in the other three plugins of powerof3                                   |

Looked at and not used: nifskope and PyNifly (3D models), FFmpeg (video and sound), SSE-Auto-Translator (translations), Wabbajack (whole mod lists), SteamDepotDownloaderGUI (needs the user's Steam account), skyrimmt (Skyrim on a Mac) and sse-mod-skyrim-search-se (a mod for inside the game).

## Phase 5 on macOS

SQLite migration 5 stores one selected Skyrim SE folder and a local tools list. The launcher reads Steam's folder from the Windows registry, Steam library paths and the install directory for app 489830. A manual selection must contain SkyrimSE.exe and Data/Skyrim.esm. The version reader follows bounded PE32+ resource offsets to the fixed file version without loading code. Skyrim SE 1.5.97 has the placeholder 1.0.0.0 there, so the reader then takes the product version text. A missing or unreadable runtime blocks the check. SKSE presence alone says nothing about compatibility.

A demo has a marker and an empty Data folder. Selecting a demo, binding its Data folder for deployment and applying a preview are three separate actions. The native picker supplies new paths. The interface sends profile revisions, group names and tool IDs. Checks never start the game.

Claude 1 wrote the profile file storage and its unit tests. Claude 2 built the launcher, focus handling and component tests. Codex integrated the screen and storage with the desktop commands, game detection, version reader, tool registry, database migration and deployment engine. Additional tests exercise those parts together with real ZIPs, SQLite and temporary data.

### Profile data

Each group lives under `profiles/<id>` in the library. Matching files are staged on the library volume and linked from that temporary copy into the new profile path. The source and other profiles keep independent copies. A stopped import can leave a subset of complete files. Reimporting the same folder skips matching bytes. Saves, INI files and plugin lists get one full flush per transfer. Export stages a fresh child folder and publishes it with an exclusive rename on macOS and Windows. Do not move or edit the participating folders during transfer. The library needs hard link support. A link, special file or unsafe name blocks only its own group, and the launcher shows the reason there. Import limits are 50,000 entries scanned, 32 GiB per group and 16 MiB per INI or plugin list.

### Starting programs

`Store::tool_path` and `Store::game_path` turn a request from the page into a path, and only the desktop starts it. A tool is looked up by its ID. The game is always `SkyrimSE.exe` or `skse64_loader.exe` in the selected folder. Neither can be added as a tool, because tools start without the launch checks. Windows resolves paths to a form like `\\?\C:\Games`, which many programs cannot handle. They get the usual spelling, provided that it leads back to the same file.

The desktop makes the quick checks, asks for confirmation and resolves the program again. For the game it now also compares every file of the saved profile. It starts nothing if the program is no longer the one that was confirmed. Any check with the level `blocked` stops the game. `LaunchState.blockers` has the real number of problems, since the list ends after 20 problems with plugins and files.

On Windows, `crates/run` [starts the program](#starting-programs) in its own folder. The confirmation says so if the program was downloaded. On a Mac, `open` starts Mac apps.

### References

- [Vortex profile management](https://github.com/Nexus-Mods/Vortex/blob/50655f6e3d8233a090ede6ba645646baf055f96d/src/renderer/src/extensions/profile_management/index.ts), GPL v3, registers files for synchronisation to and from profiles. Atrium currently makes those transfers explicit so a switch cannot replace live settings.
- [MO2 Skyrim SE support](https://github.com/ModOrganizer2/modorganizer-game_bethesda/blob/a6a23403134afe08645aa97d6d376aab9d2ba861/src/games/skyrimse/gameskyrimse.cpp) and [local saves](https://github.com/ModOrganizer2/modorganizer-game_bethesda/blob/a6a23403134afe08645aa97d6d376aab9d2ba861/src/gamebryo/gamebryolocalsavegames.cpp) informed the Steam ID, plugin list names and separation of save storage from live redirection. Upstream licence unconfirmed for this plugin. No upstream code was copied.
- [MO2 game version](https://github.com/ModOrganizer2/modorganizer-game_bethesda/blob/a6a23403134afe08645aa97d6d376aab9d2ba861/src/gamebryo/gamegamebryo.cpp#L139-L149), upstream licence unconfirmed, and [SKSE64](https://github.com/ianpatt/skse64/blob/e641c64c52385cf32b8474eabcc3d42d51125d18/skse64_loader_common/IdentifyEXE.cpp), under its own licence. Both read the ProductVersion text as well as the numbers, because some game builds have only a placeholder in the numbers. They ask Windows for it. Atrium reads the file itself, so the same check works on a Mac. No upstream code was copied.
- MO2 at commit [4ba22f0](https://github.com/ModOrganizer2/modorganizer/blob/4ba22f0d8b6f9e08e44008b8395cd774551b4ebe/src/spawn.cpp), GPL v3 or later: `spawn.cpp`, `processrunner.cpp` and `executableslist.cpp`. MO2 creates the process itself in a chosen folder and handles missing administrator rights as a separate case. It sets `SteamAPPId` and offers to start Steam if the game folder has Steam's library. Atrium leaves administrator rights to Windows. It sets that variable for Skyrim but does not start Steam, so its confirmation asks for Steam to be started first.
- Vortex at commit [50655f6](https://github.com/Nexus-Mods/Vortex/blob/50655f6e3d8233a090ede6ba645646baf055f96d/src/renderer/src/util/StarterInfo.ts), GPL v3: `StarterInfo.ts` starts a tool in its chosen folder, or in the folder of its program. Atrium always uses the folder of the program. No upstream code was copied from either.

### Verification boundary

The packaged Mac test app ran launch checks on a private demo, selected it for deployment and previewed the default profile. The automated tests also deploy and purge conflicting ZIPs there, switch between independent save folders and restore an original from an upgraded Phase 4 catalogue. The recovery test stops a deployment at each of its changes to the disk or journal, then each rollback in the same way. On a Mac that makes 49 points and 644 combinations. Windows needs fewer flushes and has fewer of both.

Starting programs and cancelling a deployment have not been tried on Windows. A Mac only type-checked the code for starting programs with the Windows switches turned on. Try the following on a Windows PC, with no real mods at stake.

1. Run SKSE and Skyrim with Steam open, then once with Steam closed. The confirmation must be in front of the window, and **Cancel** must start nothing.
2. Change the mod list without saving, or rename `Data/Skyrim.esm`. Skyrim and SKSE must be blocked with a reason. Tools must still start.
3. Add LOOT or xEdit from a folder with spaces and accents in its name. It must find its own files.
4. Run a tool that needs administrator rights. Accept once and decline once. Declining must show an error and leave Atrium usable.
5. Run a tool that was just downloaded, and one on a network drive.
6. Close Atrium while Skyrim runs. The game must keep running.
7. Deploy a few thousand files to a test folder and cancel while Atrium copies them. The folder must be exactly as before, with no `.atrium-` folder left in it. Then apply the same preview and let it finish.

The full Phase 5 exit test remains open. On Windows, validate actual installations and editions, launch Skyrim and SKSE, safely route saves, settings, plugin lists and output, and switch two profiles without cross-writing. Keep game deployment disabled until the Windows checks pass.
