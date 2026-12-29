# State of Atrium

The handoff between agents. Read it before you start and update it before you stop.
Rules are in [CLAUDE.md](CLAUDE.md), the plan is in [DEVELOPMENT.md](DEVELOPMENT.md). Git has the history.

**Updated:** 2026-12-29, at commit `35a13fc`

## How to use this file

1. Run `git fetch`, then compare the commit above with `origin/main`. Newer commits win over this file.
2. Add your task to "In progress" with its files. Do not edit files that another row names.
3. When you stop, remove your row, correct the sections below and set the date and commit above.
4. Replace old text, do not add a diary. Keep it to about one page.
5. Write "tested" only for what you ran, and say where: Mac, GitHub or the Windows VM.
6. This repository is public: no keys, names, emails or local paths.

## In progress

| Task                    | Who   | Files or area    | Branch | Next step         |
| ----------------------- | ----- | ---------------- | ------ | ----------------- |
| Test round 1, see below | Codex | None, tests only | main   | Start with test 1 |

## Test round 1 for Codex

Use the app like a player would, in the Windows VM. Use the build of `8ab2699` in the folder `build15`, with its test library and the spare copy of Skyrim. Change no code.

1. **Downloads:** download one small mod in Browse. Is the page clear? Does the speed graph move? Is the download still listed after a restart?
2. **Several mods:** import three archives at once. Note the time until each can be used, and whether the app stays responsive.
3. **Profiles:** deploy another profile, then deploy Stress again. Note both times.
4. **Older Skyrim:** purge, then Settings, Change version, 1.6.640, Download (11.5 GB, Steam open). Does the progress make sense? Change to it, then change back.
5. **Kill:** during one of these changes, end Atrium in Task Manager and start it again. The game must be one complete version, and the folder ending in `(kept by Atrium)` must not stay after changing back.
6. **Look:** visit every page at a normal and a small window size. Note cut off text, wrong alignment, unclear words and dead ends.

Limits:

- Never change the Steam copy of Skyrim. Do not press Newest. If Settings names another folder than the spare copy, stop.
- Never type or read a Nexus key or a password. Do not sign out, endorse, track or post.
- Leave Windows Defender on, install nothing, and delete only what a test made.

Write each result under "Feedback": what you did, what you expected, what happened, and how bad it is (blocks, annoying, small). No screenshots in the repository. A test that you could not do is "not tested", with the reason. Then remove your row. The coding session fixes, Codex checks again.

## Feedback

Nothing yet.

## Works

- Windows VM, on a spare copy of Skyrim: changing 1.6.1170 to 1.6.640 and back restored every file.
- Windows VM: Launch says when the profile is not deployed and offers Deploy. Skyrim then starts with SKSE and the mods of the profile Stress, up to the main menu.
- GitHub: all Windows tests passed for `8ab2699`. The Mac job did not run, because no Mac was free.

## Not tested on Windows yet

- The Download button for older Skyrim versions with the real Steam
- The Downloads page
- Settings files of Keyword Item Distributor 5, Base Object Swapper 4, AnimObject Swapper 3 and Crafting Recipe Distributor 5 in their own folders, with the real plugins in the game. Tests with made-up plugins pass on the Mac.
- Killing Atrium while a version change moves files, and the clean-up at the next start
- Importing several mods at once, and switching between large profiles

## Known problems

- In builds before `35a13fc`, Skyrim shows a message at the start that Keyword Item Distributor or Base Object Swapper found settings files in the Data folder. Do not report it for those builds. A newer build offers Deploy again, which moves the files.
- Files with `_KID` or `_SWAP` in the middle of the name, such as `Oak_KID_2.ini`, stay at the top of Data, although the plugins would read them in the folder too.
- If Atrium is killed right after a version change succeeds, the download folder of Steam can stay behind.

## Next

1. Codex finishes test round 1, and the coding session fixes what it finds.
2. Register Atrium with Nexus Mods. The owner sends the email.

## Waiting for the owner

- When may Atrium deploy to a real Skyrim folder? Normal builds cannot do it until this is decided.
- "Newest" in the version changer updates the real Steam copy. Ask before testing it.
