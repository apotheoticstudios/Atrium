<!--
The text for the page of Atrium on Nexus Mods. Nothing here is posted by itself.
"limit:" marks what is only true for this version. Search for it, and take the lines out once they are not true any more.
"owner:" marks what the owner has to fill in or decide.
The editor of Nexus Mods does not read Markdown, so set headings, lists and links there. Pictures are uploaded on their own.
-->

# Atrium

**Atrium is a free, open mod manager for Skyrim Special Edition on Windows that finds, installs and checks your mods, and tells you in plain words what is wrong and how to put it right.**

<!-- limit: real-folder -->

> **This is an early version for trying out.** It cannot put mods into your real Skyrim folder yet, only into an empty test folder. Do not move your game to it yet.

![The mods of a profile](pictures/mods.png)

## What it can do

- **Browse and install.** Look through the mods and collections on Nexus Mods inside Atrium. **Install** also gets the mods that a mod needs. With a free account, you press the download button on the website for each file.
- **Pick the right file.** Many mods have one file for each version of Skyrim. Atrium takes the one for yours, if its author says which one that is.
- **Profiles.** Keep several lists of mods side by side. They share one library, so a mod takes its space only once.
- **Deploy and purge.** One button puts the mods in place, and another takes them out. Files that were there before come back.
- **Conflicts.** See which mods change the same files, and choose the winner for two mods, a folder or a single file.
- **Problems.** After each change, Atrium looks for missing requirements, wrong versions and plugins that would stop Skyrim. Most lines have a button that puts it right.
- **Load order.** Sort your plugins with the rules of LOOT. You see what would move before anything changes.
- **Help after a crash.** A report shows the likely causes and what you changed since the last good start.
- **Tools.** Run Pandora, BodySlide and other programs from Atrium. What Pandora and BodySlide make becomes a mod that you can switch off.
- **Bring your mods along.** Import from Mod Organizer 2 and Vortex. Nothing changes there.

![Problems, each with a button](pictures/problems.png)

![Browse](pictures/browse.png)

![Collections](pictures/collections.png)

### Four tools of its own

- **Outfit builder** makes the clothes of all your mods fit the body you use. A few of them can need BodySlide.
- **NPC clothing** gives the people in Skyrim clothes from your mods. It needs Spell Perk Item Distributor.
- **NPC looks** gives them shapes, skins and tattoos from your mods. It needs RaceMenu and Address Library.
- **Mod settings** changes the settings of your mods while Skyrim is closed. It needs SkyUI if they should count in every save.

These tools are for adults in the game only. Children always stay as they are.

<!-- limit: tools -->

> Nobody has tried these four tools in the game yet.

![Outfit builder](pictures/outfit-builder.png)

![NPC clothing](pictures/npc-clothing.png)

![NPC looks](pictures/npc-looks.png)

![Mod settings](pictures/mod-settings.png)

## What makes it different

- **It explains.** Problems are in plain words, and most have a button that solves them. A button that cannot be used says why.
- **One place for all.** Finding mods, load order, conflicts, tools, crash reports and the clothes of the people in the game are in one window.
- **It goes by your setup.** If a mod comes in several versions, for example for different bodies, Atrium looks at what you use and recommends one, with the reason.
- **You can go back.** Undo changes to a profile, use the old version of a mod again, or purge.
- **It is open.** Everybody can read the source, change it and share it.

## What you need

- Windows 10 or 11, 64-bit
- Skyrim Special Edition for PC, version 1.5.97 or newer
- An account on Nexus Mods to download mods. A free one is enough.
- Free space for your mods, on the same drive as the folder they go into
- Atrium brings none of the mods and tools that it works with. You install them like any other mod.

### What it asks for and where it connects to

- Atrium asks for your personal API key of Nexus Mods. It is kept in the Windows Credential Manager and is only sent to Nexus Mods. **Sign out** deletes it.
- It connects to Nexus Mods to show, download and update mods, and to GitHub for the newest rules of LOOT.
- Two things are off until you turn them on: downloads from other websites that you add yourself, and sending notes about solved problems to a GitHub repository of your own.

<!-- limit: registration -->

> Atrium is not registered with Nexus Mods yet. Until then it uses your personal key, which is only meant for testing.

## How to install

<!-- limit: installer -->

1. Atrium has no installer. Download the file and unpack the whole folder to a place of your choice.
2. Keep all files of the folder together and start `atrium.exe`.
3. Atrium looks for your Skyrim. Press **Start**.
4. Follow the [beginner’s guide](https://github.com/apotheoticstudios/Atrium/blob/main/docs/guide.md). It goes from the first start to a game with mods, and back again.

To remove Atrium, press **Purge mods** first. Then delete its folder, and the library if you do not need it any more. The guide says where it is.

## Known limits

<!-- limit: real-folder -->

- This version cannot deploy to the real Skyrim folder, only to an empty test folder. Skyrim starts without your mods.

<!-- limit: installer -->

- There is no installer and no automatic update. To update, unpack the new version in place of the old one. Your library stays.

<!-- limit: registration -->

- Atrium is not registered with Nexus Mods yet, so you have to copy a personal key once.

<!-- limit: tools -->

- The four tools of Atrium were tested with made-up mods only, not in the game.

<!-- limit: testing -->

- Much of Atrium was only tested with made-up mods and in a virtual machine. Expect faults, and please report them.

<!-- These stay true for now. -->

- Atrium is made for Skyrim Special Edition only.
- A newer version can change your library so that older versions cannot open it. Atrium copies its list of mods and profiles first.
- The rules for sorting need your Skyrim folder.
- Windows may warn you at the first start, because it does not know the program.

## Help

Ask in the comments, or [open an issue on GitHub](https://github.com/apotheoticstudios/Atrium/issues). **Logs** > **Save report** puts together what is needed to help you. It leaves out names, folders and keys, and you see it before you share it.

## Open source

Atrium is under the GNU General Public License, version 3. The source is [on GitHub](https://github.com/apotheoticstudios/Atrium). You may use, change and share it, as long as it stays under that licence and comes with its source.

<!-- owner: Nexus Mods wants to know how AI was used. Check that this sentence is right, and choose the tags that fit. -->

Much of the code of Atrium and this text were written with AI tools. The pictures are real pictures of Atrium. The mods and names in them are made up.

## Credits

- [LOOT](https://github.com/loot/loot), with libloot and its list for Skyrim: sorting and advice for plugins
- [OSkin NG](https://github.com/Aietos/OSkin-NG): how NPC looks changes skins in the game
- [CommonLibSSE-NG](https://github.com/alandtse/CommonLibSSE-NG): the base of the two small parts that run in the game
- [Tauri](https://github.com/tauri-apps/tauri), [Rust](https://github.com/rust-lang/rust), [React](https://github.com/facebook/react) and SQLite: what Atrium is built with
- The fonts Radio Canada and Red Hat Mono

Atrium also learned from the open source of [Mod Organizer 2](https://github.com/ModOrganizer2/modorganizer), [Vortex](https://github.com/Nexus-Mods/Vortex), [Wrye Bash](https://github.com/wrye-bash/wrye-bash), [xEdit](https://github.com/TES5Edit/TES5Edit) and others. The [full list with licences](https://github.com/apotheoticstudios/Atrium/blob/main/DEVELOPMENT.md) is in the source.

Thank you to the authors of BodySlide and Outfit Studio, Pandora Behaviour Engine+, Spell Perk Item Distributor, RaceMenu, Address Library, SkyUI and SKSE. Atrium does not include their files. The Outfit builder is based on the code of BodySlide and its library nifly, which are under GPL-3.0 like Atrium.

<!-- owner: Who else should be named here? -->
