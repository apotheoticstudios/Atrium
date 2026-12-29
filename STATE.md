# State of Atrium

The handoff between agents. Read it before you start and update it before you stop.
Rules are in [CLAUDE.md](CLAUDE.md), the plan is in [DEVELOPMENT.md](DEVELOPMENT.md). Git has the history.

**Updated:** 2026-12-29, at commit `8ab2699`

## How to use this file

1. Run `git fetch`, then compare the commit above with `origin/main`. Newer commits win over this file.
2. Add your task to "In progress" with its files. Do not edit files that another row names.
3. When you stop, remove your row, correct the sections below and set the date and commit above.
4. Replace old text, do not add a diary. Keep it to about one page.
5. Write "tested" only for what you ran, and say where: Mac, GitHub or the Windows VM.
6. This repository is public: no keys, names, emails or local paths.

## In progress

| Task                       | Who                 | Files or area    | Branch | Next step                                        |
| -------------------------- | ------------------- | ---------------- | ------ | ------------------------------------------------ |
| Windows tests of `8ab2699` | Coordinator session | None, tests only | main   | Deploy from the Launch notice, then start Skyrim |

## Works

- Windows VM, on a spare copy of Skyrim: changing 1.6.1170 to 1.6.640 and back restored every file.
- Windows VM: Launch says when the profile is not deployed and offers Deploy.
- GitHub: all Windows tests passed for `8ab2699`. The Mac job did not run, because no Mac was free.

## Not tested on Windows yet

- Deploy from the Launch notice, followed by Launch
- The Download button for older Skyrim versions with the real Steam
- The Downloads page
- Killing Atrium while a version change moves files, and the clean-up at the next start
- Importing several mods at once, and switching between large profiles

## Known problems

- If Atrium is killed right after a version change succeeds, the download folder of Steam can stay behind.

## Next

1. Finish the Windows tests above and fix what they find.
2. Register Atrium with Nexus Mods. The owner sends the email.

## Waiting for the owner

- When may Atrium deploy to a real Skyrim folder? Normal builds cannot do it until this is decided.
- "Newest" in the version changer updates the real Steam copy. Ask before testing it.
