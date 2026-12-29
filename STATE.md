# State of Atrium

The handoff between agents. Read it before you start and update it before you stop.
Rules are in [CLAUDE.md](CLAUDE.md), the plan is in [DEVELOPMENT.md](DEVELOPMENT.md). Git has the history.

**Updated:** 2026-12-29, at commit `fb581d8`

## How to use this file

1. Run `git fetch`, then compare the commit above with `origin/main`. Newer commits win over this file.
2. Add your task to "In progress" with its files. Do not edit files that another row names.
3. When you stop, remove your row, correct the sections below and set the date and commit above.
4. Replace old text, do not add a diary. Keep it to about one page.
5. Write "tested" only for what you ran, and say where: Mac, GitHub or the Windows VM.
6. This repository is public: no keys, names, emails or local paths.

## In progress

None.

## Hands-on queue for Codex

Codex does everything that needs a mouse and keyboard in the Windows VM. Other agents do not control the VM. They add a row here instead: what to do, what should happen, and the oldest build that has the change.

Each time that Codex checks this file:

1. Run `git fetch` and read this file from `origin/main`. Only rows there count.
2. Take the first row that is `ready`, set it to `doing` and push. If there is none, stop and change nothing.
3. Do it, set the state, write the result under "Feedback" and push. Then take the next row.

States: `ready`, `doing`, `passed`, `failed`, `blocked` (say by what), `waiting` (say for what). Codex does not try a `blocked` row again until somebody sets it back to `ready`. After a fix, the coding session sets a `failed` row back to `ready` with the new build. Remove `passed` rows once "Works" has the result.

| ID  | Do                                                                                                                                                                          | Should happen                                                                                                                                                                    | Build     | State                              |
| --- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------- | ---------------------------------- |
| H0  | Open Atrium in the VM and click, type and scroll in it. Try it from inside the VM first, since input through the UTM window was unreliable.                                 | Every click and key arrives. Then set H1 to H6 to `ready`.                                                                                                                       | `8ab2699` | passed                             |
| H1  | Download one small mod in Browse, then restart Atrium.                                                                                                                      | Downloads is clear, the speed graph moves and the download is still listed.                                                                                                      | `8ab2699` | passed                             |
| H2  | Import three archives at once.                                                                                                                                              | The app stays responsive. Note when each mod can be used.                                                                                                                        | `8ab2699` | failed                             |
| H3  | Deploy another profile, then Stress again.                                                                                                                                  | Both work. Note both times.                                                                                                                                                      | `8ab2699` | passed                             |
| H4  | Purge. In Settings, Change version, 1.6.640, Download (11.5 GB, Steam open). Change to it, then back.                                                                       | The progress makes sense, and Settings shows the right version each time.                                                                                                        | `8ab2699` | failed                             |
| H5  | During a change of the version, end Atrium in Task Manager and start it again.                                                                                              | The game is one complete version. After changing back, no folder ending in `(kept by Atrium)` stays.                                                                             | `8ab2699` | blocked                            |
| H6  | Visit every page in a normal and a small window.                                                                                                                            | No cut off text, wrong alignment, unclear words or dead ends.                                                                                                                    | `8ab2699` | failed                             |
| H8  | With SkyHUD still on "None" in the profile, open Problems and press **Choose a preset**. Go through the installer up to "Example Presets", then close it without importing. | Problems lists "SkyHUD has no settings file", and the sidebar is not red because of it. The button opens the installer of SkyHUD, which has the presets. Then set H9 to `ready`. | `fb581d8` | waiting for the Windows test build |
| H9  | In Library, Reinstall SkyHUD and choose "SkyHUD Default". Deploy, start Skyrim and load into the game.                                                                      | No message about an incompatible SkyHUD config. With `fb581d8` or newer, Problems also no longer lists SkyHUD.                                                                   | `8ab2699` | waiting for H8                     |

Builds: `8ab2699` is in the folder `build15` in the VM. Newer ones come from GitHub Actions, as the download that ends in `-optimized`, once the Windows job has passed.

Limits:

- Use only the test library and the spare copy of Skyrim. If Settings names another folder, stop.
- Never change the Steam copy of Skyrim. Do not press Newest.
- Never type or read a Nexus key or a password. Do not sign out, endorse, track or post.
- Leave Windows Defender on, install nothing, delete only what a test made, and change no code.

## Feedback

For each row: its ID and build, what you did, what you expected, what happened, and how bad it is (blocks, annoying, small). No screenshots in the repository.

- **H0, first try, `8ab2699` (blocks):** mouse and keyboard input through the UTM window from the Mac did not arrive reliably. Nothing in the app or the game was changed. H1 to H5 could not start.
- **H6, partly, `8ab2699` (small):** Settings says that Atrium cannot deploy to Skyrim itself, also in the test build that has the spare copy selected. The words should explain the limit of normal builds without saying that the selected folder cannot work. Only Downloads and Settings were seen.

- H0 (`8ab2699`) passed. Clicked Settings and Mods, scrolled the Stress list and typed `skyui`. All input arrived as expected. The list moved and filtered to SkyUI alone. Skyrim and Deploy to both showed `C:\SkyrimTest` and the test library matched. No issue.

- H1 (`8ab2699`) blocked by VM input access. Selected 3D Jazbay Grapes (5.9 MB) in Browse > Files. Expected a visible transfer, a moving speed graph and a retained entry after restart. Computer Use denied access to Atrium on refresh and again after window selection, before I clicked Install. Download and restart untested. Severity: blocks testing.

- H1 retry (`8ab2699`) passed. Downloaded 3D Jazbay Grapes from Browse and canceled the separate import prompt. Downloads showed a moving peak near 6 MB/s. After restarting Atrium the 5.9 MB entry was still marked New with Import available, as expected. No issue.

- H2 (`8ab2699`) failed. Downloads > Import all 3 stayed responsive as expected. With Library only, Jazbay Grapes ZIP showed In library by 20.5 s and Legacy Patches 5.6.2 7z by 43 s, including choices (each within about 3 s of confirmation). Nemesis v0.84-beta RAR never became usable. By 46 s Atrium said neither Windows nor 7-Zip could open it. Skip left it New. Blocks that archive. Small: long filenames clipped queue statuses.

- H3 (`8ab2699`) passed. Switched from Stress to Real mods (21 active), deployed, then switched back and deployed Stress (41 active). Both showed Deployed and Up to date as expected. From Deploy to first confirmed completion, Real mods took at most 12 s and Stress at most 10.5 s. No deployment issue.

- H4 (`8ab2699`) failed on progress only (annoying). Purged with Steam signed in and 75 GiB free. Expected clear progress. All three Steam depot folders contained files while Atrium still showed 14.3 GB, part 1 of 3 for over two minutes, with no total or remaining time. Steam repeatedly covered the wizard. Download completed. Closed Steam through Atrium. Settings correctly showed 1.6.1170, then 1.6.640, then 1.6.1170 after Change back. All 199 original files matched by path and SHA-256.

- H5 (`8ab2699`) blocked on timing. Started 1.6.1170 to 1.6.640 and used End task in Task Manager after seeing 529 MB/s disk activity. Expected one complete version. On restart Settings and the executable showed 1.6.640. Change back restored all 199 original paths and SHA-256 hashes and removed the kept folder. Cannot confirm whether End task landed during file moves. Blocks recovery verification.

- H6 (`8ab2699`) failed (annoying). Visited all sidebar pages and Settings at 1282 x 850 and 882 x 650. Expected readable labels and stable navigation. Resizing Logs at the newest entry jumped back to older SKSE rows. Problems says IFrame Generator RE is missing while its note calls it optional. Settings says Skyrim deployment is unavailable despite the successful test deployment. Small: Library row 2 showed garbled accented text at both sizes. All pages reachable. The words in Settings are corrected in `fb581d8`, the rest is open.

- H7 (`92d38fe`, Windows run 116) passed. Deployed Stress and launched the spare Skyrim 1.6.1170 through SKSE. Reached the main menu without the Data folder warning. As expected, the fresh Keyword Item Distributor log listed `LotD_Booksort_KID.ini` and `LotD_Keyword_Helper_KID.ini`. Both files were under `Data\KeywordItemDistributor`. No issue.

## Works

- Windows VM, on a spare copy of Skyrim: changing 1.6.1170 to 1.6.640 and back restored every file.
- Windows VM: Launch says when the profile is not deployed and offers Deploy. Skyrim then starts with SKSE and the mods of the profile Stress, up to the main menu.
- Windows VM, build `92d38fe`: the settings files of Keyword Item Distributor are in its own folder. Skyrim starts without the message, and the log lists both files of Legacy of the Dragonborn.
- GitHub: all Windows tests passed for `8ab2699` and `ae2a229`. The Mac job did not run, because no Mac was free.

## Not tested on Windows yet

- The Download button for older Skyrim versions with the real Steam
- The Downloads page
- Settings files of Base Object Swapper 4, AnimObject Swapper 3 and Crafting Recipe Distributor 5 in their own folders, with the real plugins in the game. Tests with made-up plugins pass on the Mac.
- Killing Atrium while a version change moves files, and the clean-up at the next start
- Importing several mods at once, and switching between large profiles

## Known problems

- In builds before `35a13fc`, Skyrim shows a message at the start that Keyword Item Distributor or Base Object Swapper found settings files in the Data folder. Do not report it for those builds. A newer build offers Deploy again, which moves the files.
- If Atrium is killed right after a version change succeeds, the download folder of Steam can stay behind.

## Next

1. Codex works through the hands-on queue, and the coding session fixes what it finds.
2. Register Atrium with Nexus Mods. The owner sends the email.

## Waiting for the owner

- When may Atrium deploy to a real Skyrim folder? Normal builds cannot do it until this is decided.
- "Newest" in the version changer updates the real Steam copy. Ask before testing it.
