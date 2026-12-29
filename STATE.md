# State of Atrium

The handoff between agents. Read it before you start and update it before you stop.
Rules are in [CLAUDE.md](CLAUDE.md), the plan is in [DEVELOPMENT.md](DEVELOPMENT.md). Git has the history.

**Updated:** 2026-12-29, at commit `ae2a229`

## How to use this file

1. Run `git fetch`, then compare the commit above with `origin/main`. Newer commits win over this file.
2. Add your task to "In progress" with its files. Do not edit files that another row names.
3. When you stop, remove your row, correct the sections below and set the date and commit above.
4. Replace old text, do not add a diary. Keep it to about one page.
5. Write "tested" only for what you ran, and say where: Mac, GitHub or the Windows VM.
6. This repository is public: no keys, names, emails or local paths.

## In progress

None.

## Test round 1 for Codex

Use the app like a player would, in the Windows VM. Use the build of `8ab2699` in the folder `build15`, with its test library and the spare copy of Skyrim. Change no code.

1. **Downloads:** download one small mod in Browse. Is the page clear? Does the speed graph move? Is the download still listed after a restart?
2. **Several mods:** import three archives at once. Note the time until each can be used, and whether the app stays responsive.
3. **Profiles:** deploy another profile, then deploy Stress again. Note both times.
4. **Older Skyrim:** purge, then Settings, Change version, 1.6.640, Download (11.5 GB, Steam open). Does the progress make sense? Change to it, then change back.
5. **Kill:** during one of these changes, end Atrium in Task Manager and start it again. The game must be one complete version, and the folder ending in `(kept by Atrium)` must not stay after changing back.
6. **Look:** visit every page at a normal and a small window size. Note cut off text, wrong alignment, unclear words and dead ends.
7. **Settings files:** for this test, use a build of `ae2a229` or newer instead. Deploy Stress and start Skyrim. The message of Keyword Item Distributor about files in the Data folder must be gone, and its log must list both files of Legacy of the Dragonborn, `LotD_Booksort_KID.ini` and `LotD_Keyword_Helper_KID.ini`.

Limits:

- Never change the Steam copy of Skyrim. Do not press Newest. If Settings names another folder than the spare copy, stop.
- Never type or read a Nexus key or a password. Do not sign out, endorse, track or post.
- Leave Windows Defender on, install nothing, and delete only what a test made.

Write each result under "Feedback": what you did, what you expected, what happened, and how bad it is (blocks, annoying, small). No screenshots in the repository. A test that you could not do is "not tested", with the reason. Then remove your row. The coding session fixes, Codex checks again.

## Feedback

Windows VM, Codex, round 1 attempted with the existing test library. Settings named the spare copy for both Skyrim and deployment, and reported 1.6.1170. No code, game files or deployment state were changed.

- **Environment blocker (blocks testing):** expected reliable mouse and keyboard input through UTM. Opened Settings and closed Atrium to relaunch the specified build. Explorer opened, but its address bar would not focus or accept the executable path reliably. Pointer capture, window focus and keyboard attempts did not resolve it. Atrium is closed; the VM remains running in Explorer. The executable path was not verified. This is a test-control blocker, not a confirmed Atrium defect.
- **1. Downloads — not tested:** the existing Downloads page showed a paused entry and two archives awaiting import. No new Browse download was started; speed graph movement and persistence after restart remain unverified because of the input blocker.
- **2. Several mods — not tested:** no three-archive import was started; usable times and responsiveness remain unverified because of the input blocker.
- **3. Profiles — not tested:** no profile switch or deployment was started; both deployment times remain unverified because of the input blocker.
- **4. Older Skyrim — not tested:** no purge, Steam download or version change was started because of the input blocker. Newest was not pressed.
- **5. Kill — not tested:** no version change was interrupted; recovery, completeness and kept-folder cleanup remain unverified because test 4 could not start.
- **6. Look — partial, otherwise not tested:** viewed Downloads and Settings at the existing window size; no complete page sweep or small-window check. **Small:** Settings describes deployment as a test folder and says Atrium cannot deploy to Skyrim itself, while this test build has the spare game copy selected. Expected wording that explains the test-build restriction without suggesting the selected target cannot work. No other layout defect was confirmed.

## Works

- Windows VM, on a spare copy of Skyrim: changing 1.6.1170 to 1.6.640 and back restored every file.
- Windows VM: Launch says when the profile is not deployed and offers Deploy. Skyrim then starts with SKSE and the mods of the profile Stress, up to the main menu.
- GitHub: all Windows tests passed for `8ab2699`. The Mac job did not run, because no Mac was free.

## Not tested on Windows yet

- The Download button for older Skyrim versions with the real Steam
- The Downloads page
- Settings files of Keyword Item Distributor 5, Base Object Swapper 4, AnimObject Swapper 3 and Crafting Recipe Distributor 5 in their own folders, with the real plugins in the game (test 7). Tests with made-up plugins pass on the Mac.
- Killing Atrium while a version change moves files, and the clean-up at the next start
- Importing several mods at once, and switching between large profiles

## Known problems

- In builds before `35a13fc`, Skyrim shows a message at the start that Keyword Item Distributor or Base Object Swapper found settings files in the Data folder. Do not report it for those builds. A newer build offers Deploy again, which moves the files.
- If Atrium is killed right after a version change succeeds, the download folder of Steam can stay behind.

## Next

1. Restore reliable UTM input, then Codex retries test round 1; the coding session fixes confirmed app defects.
2. Register Atrium with Nexus Mods. The owner sends the email.

## Waiting for the owner

- When may Atrium deploy to a real Skyrim folder? Normal builds cannot do it until this is decided.
- "Newest" in the version changer updates the real Steam copy. Ask before testing it.
