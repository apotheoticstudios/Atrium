# State of Atrium

The handoff between agents. Read it before you start and update it before you stop.
Rules are in [CLAUDE.md](CLAUDE.md), the plan is in [DEVELOPMENT.md](DEVELOPMENT.md). Git has the history.

**Updated:** 2026-12-30, at commit `2f436c7`

## How to use this file

1. Run `git fetch`, then compare the commit above with `origin/main`. Newer commits win over this file.
2. Add your task to "In progress" with its files. Do not edit files that another row names.
3. When you stop, remove your row, correct the sections below and set the date and commit above.
4. Replace old text, do not add a diary. Keep it to about one page.
5. Write "tested" only for what you ran, and say where: Mac, GitHub or the Windows VM.
6. This repository is public: no keys, names, emails or local paths.

## In progress

- Windows for websites whose downloads Atrium installs, for sites the user adds and for Nexus Mods
  with a Free account: `src-tauri/src/{sites,main,downloads,imports}.rs`, `crates/online/src/downloads.rs`,
  a table in `crates/storage` for the page of a mod, `ui/sites.ts`,
  `ui/features/{Settings,Browse,BrowseCollections,Downloads,DownloadsPage,Imports,Library}.tsx`,
  `ui/features/nexus.ts`, `ui/App.tsx` and their tests.

## Hands-on queue for Codex

Codex does everything that needs a mouse and keyboard in the Windows VM. Other agents do not control the VM. They add a row here instead: what to do, what should happen, and the oldest build that has the change.

Each time that Codex checks this file:

1. Run `git fetch` and read this file from `origin/main`. Only rows there count.
2. Take the first row that is `ready`, set it to `doing` and push. If there is none, stop and change nothing.
3. Do it, set the state, write the result under "Feedback" and push. Then take the next row.

States: `ready`, `doing`, `passed`, `failed`, `blocked` (say by what), `waiting` (say for what). Codex does not try a `blocked` row again until somebody sets it back to `ready`. After a fix, the coding session sets a `failed` row back to `ready` with the new build. Remove `passed` rows once "Works" has the result.

| ID  | Do                                                                                                                                                                                                                                                                                                                                                                                                     | Should happen                                                                                                                                                                                                                                                                    | Build                   | State                         |
| --- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------- | ----------------------------- |
| H2  | Import the RAR of Nemesis v0.84-beta again. If it fails, open Logs and copy the lines that start with "Unpacking:" into the feedback. Say whether 7-Zip is installed in the VM.                                                                                                                                                                                                                        | It can be used, or the message says what helps and the log says why each program failed.                                                                                                                                                                                         | `94243f5`, from run 140 | ready                         |
| H4  | Purge. In Settings, Change version, 1.6.640, Download. If it says that this version is downloaded already, write "not tested" and stop.                                                                                                                                                                                                                                                                | It counts the complete parts, such as "1 of 3 parts done", and says 14.3 GB in total.                                                                                                                                                                                            | `94243f5`, from run 140 | ready                         |
| H6  | Open Logs at the newest line and make the window smaller and larger. Look for IFrame Generator RE in Problems, and at "Deploy to" in Settings.                                                                                                                                                                                                                                                         | The newest line stays in view. Problems does not call the mod missing. Settings says "Your Skyrim folder".                                                                                                                                                                       | `94243f5`, from run 140 | ready                         |
| H8  | With SkyHUD still on "None" in the profile, open Problems and press **Choose a preset**. Go through the installer up to "Example Presets", then close it without importing.                                                                                                                                                                                                                            | Problems lists "SkyHUD has no settings file", and the sidebar is not red because of it. The button opens the installer of SkyHUD, which has the presets. Then set H9 to `ready`.                                                                                                 | `94243f5`, from run 140 | ready                         |
| H9  | In Library, Reinstall SkyHUD and choose "SkyHUD Default". Deploy, start Skyrim and load into the game.                                                                                                                                                                                                                                                                                                 | No message about an incompatible SkyHUD config. With `94243f5` or newer, Problems also no longer lists SkyHUD.                                                                                                                                                                   | `8ab2699`               | waiting for H8                |
| H10 | On the spare copy, with the profile Stress deployed: change one value in an .ini in Data\\SKSE\\Plugins with Notepad and deploy. Deploy Real mods, then Stress again. Purge and deploy Stress again. Last, change the value back and deploy. Use only these two profiles.                                                                                                                              | No notice appears at any step, and the value is still there each time that Stress is deployed. Real mods does not get it.                                                                                                                                                        | `341ba89`, from run 144 | ready                         |
| H11 | Open the profile Real mods. In Settings, set Downloads at once to 1. In Browse, press **Install** at a small mod that lists another small one under Required. Then do the same with a small mod that has a FOMOD installer.                                                                                                                                                                            | No import window opens. The second download waits for the first. Both mods get their name, version, author and category, and are active in Real mods. Only the FOMOD mod shows pages. With a free account, the pages of both mods open one after another.                        | `bdd315a`, from run 148 | ready                         |
| H12 | In Library, add a mod from H11 to a second profile, then delete it. Afterwards set Downloads at once back to 5.                                                                                                                                                                                                                                                                                        | The question names both profiles. The mod is gone from the library and from both.                                                                                                                                                                                                | `bdd315a`, from run 148 | ready                         |
| H13 | In Browse, Collections, install a small collection (at most 20 mods and 500 MB) into a new profile. Pause it halfway, close Atrium, start it and press **Continue**.                                                                                                                                                                                                                                   | Nothing is downloaded twice. At the end it says Ready, and the new profile has the mods. Whatever cannot be installed is under Needs you with a reason.                                                                                                                          | `bdd315a`, from run 148 | ready                         |
| H14 | With Stress deployed on the spare copy, turn off one mod and look at Deploy and Problems. Press **Launch**.                                                                                                                                                                                                                                                                                            | Deploy has the number 1, and Problems says nothing about deploying. Launch deploys, then Skyrim starts without that mod and without a question.                                                                                                                                  | `bdd315a`, from run 148 | ready                         |
| H15 | Import two small archives that you made for this test, and take both out of the profile. In Library, right-click a mod and choose **Delete all unused mods**. Clear the tick of every mod that you did not import for this test, then press Delete.                                                                                                                                                    | All of "In no profile" is ticked at first, and nothing of "Older versions". After that, the heading shows a dash and the button counts 2. Only these two mods are gone, and the total size at the bottom left is smaller.                                                        | `b543b22`, from run 152 | ready                         |
| H16 | On the spare copy, with Stress deployed: add a line with Notepad to a .txt or .psc of a mod in Data, but not in SKSE\\Plugins or MCM. Turn off another mod and press **Launch**. Press **Keep the changed file**. Then do the same again with **Deploy** and **Use the original file**. Last, delete such a file and deploy. At the end, delete the mod Changed files and turn the other mod on again. | "A mod file was changed" asks which one you want, without red. Keeping it adds the mod Changed files, and Skyrim starts with the changed file. The original comes back with the other button. For the deleted file it says "A mod file is missing", and **Put it back** does so. | `b543b22`, from run 152 | ready                         |
| H17 | In Library, take a mod from Nexus Mods out of the open profile, then find it in Browse and press **Enable**. Open a mod that requires SKSE. Start a small collection (as in H13), pause it, close Atrium and start it again.                                                                                                                                                                           | The mod is active again without a download. SKSE says "In the game folder". Collections in the sidebar has a dot until the collection is finished.                                                                                                                               | `fa47c21`, from run 154 | ready                         |
| H18 | Without installing anything, open these in Browse: JContainers SE, RaceMenu and Address Library for SKSE Plugins. Look at the line at the top and at **Files**. Then press **Install** at JContainers SE, with a profile that is not Real mods.                                                                                                                                                        | With Skyrim 1.6.1170, JContainers and RaceMenu say which older version is installed and why, and Address Library gets its newest file. Files for other versions say "For another Skyrim". The JContainers that arrives is for 1.6.1170, and Problems does not list it.           | `2f436c7`               | waiting for its Windows build |

`341ba89`, `43ddacf` and the first build with windows for websites each change the library, and older builds cannot open it afterwards. So go from top to bottom, or use the newest build for all rows.

Builds: `8ab2699` is in the folder `build15` in the VM. Newer ones come from GitHub Actions, as the download that ends in `-optimized`, once the Windows job has passed.

Limits:

- Use only the test library and the spare copy of Skyrim. If Settings names another folder, stop.
- Never change the Steam copy of Skyrim. Do not press Newest.
- Never type or read a Nexus key or a password. Do not sign out, endorse, track or post.
- Leave Windows Defender on, install nothing, delete only what a test made, and change no code.

## Feedback

For each row: its ID and build, what you did, what you expected, what happened, and how bad it is (blocks, annoying, small). No screenshots in the repository.

- **H2, `8ab2699`:** the ZIP could be used after 20 s and the 7z after 43 s, and the app stayed responsive. The RAR of Nemesis v0.84-beta could not be opened. The log of that build does not say why. `94243f5` writes it down. Long file names clipped the status in the import queue. Corrected in `fa47c21`.
- **H4, `8ab2699`:** the download stood at "14.3 GB, part 1 of 3". Steam gives its files their full size right away and takes all three parts at once. Corrected in `94243f5`. Steam also covers the window of Atrium at times, which Atrium does not control.
- **H6, `8ab2699`:** Logs jumped to older lines when the window changed, Problems called an optional mod missing, and Settings said that Atrium cannot deploy to Skyrim. Corrected in `94243f5`. The garbled name in Library is no fault, since Atrium keeps the name that the file has.

## Works

- Windows VM, `8ab2699`, on a spare copy of Skyrim: Steam downloaded 1.6.640. Changing to it and back restored all 199 files with the same contents.
- Windows VM, `8ab2699`: Atrium was ended in Task Manager during such a change. The game was one complete version, and changing back restored all 199 files. Nobody knows whether files were moving at that moment. The automatic tests stop at every step of it and pass on Windows.
- Windows VM, `8ab2699`: a download from Browse shows its speed and is still listed after a restart.
- Windows VM, `8ab2699`: switching between profiles with 21 and 41 active mods and deploying them took at most 12 s each.
- Windows VM: Launch says when the profile is not deployed and offers Deploy. Skyrim then starts with SKSE and the mods of the profile Stress, up to the main menu.
- Windows VM, build `92d38fe`: the settings files of Keyword Item Distributor are in its own folder. Skyrim starts without the message, and the log lists both files of Legacy of the Dragonborn.
- GitHub: all Windows tests passed for `8ab2699`, `ae2a229`, `94243f5`, `341ba89`, `026aab8` and `b543b22`. For the last four, the Mac job passed as well.

## Not tested on Windows yet

- H15 to H18 in the app itself. Deleting 300 made-up mods took 5.5 s on the Mac, one by one.
- Everything in H11 to H14 with real downloads and a real start of Skyrim. The automatic tests use made-up mods and downloads.
- Settings that change in the game and stay with their profile (`341ba89`), in the app itself. The automatic tests pass on Windows, and H10 is the hands-on test.
- Settings files of Base Object Swapper 4, AnimObject Swapper 3 and Crafting Recipe Distributor 5 in their own folders, with the real plugins in the game. Tests with made-up plugins pass on the Mac.

## Known problems

- In builds before `35a13fc`, Skyrim shows a message at the start that Keyword Item Distributor or Base Object Swapper found settings files in the Data folder. Do not report it for those builds. A newer build offers Deploy again, which moves the files.
- If Atrium is killed right after a version change succeeds, the download folder of Steam can stay behind.

## Next

1. Codex works through the hands-on queue, and the coding session fixes what it finds.
2. Register Atrium with Nexus Mods. The owner sends the email.

## Waiting for the owner

- When may Atrium deploy to a real Skyrim folder? Normal builds cannot do it until this is decided.
- "Newest" in the version changer updates the real Steam copy. Ask before testing it.
