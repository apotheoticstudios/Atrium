# Your first modded Skyrim

This guide is for you if you have never modded Skyrim. It takes you from the first start of Atrium to a game with mods, and back again. Words in **bold** are the names of buttons and pages.

1. [What Atrium does](#what-atrium-does)
2. [Start Atrium](#start-atrium)
3. [Sign in to Nexus Mods](#sign-in-to-nexus-mods)
4. [Install your first mod](#install-your-first-mod)
5. [Deploy and launch](#deploy-and-launch)
6. [When Problems says something](#when-problems-says-something)
7. [Profiles](#profiles)
8. [Install a collection](#install-a-collection)
9. [Tools](#tools)
10. [Update your mods](#update-your-mods)
11. [Back to a game without mods](#back-to-a-game-without-mods)
12. [Get help](#get-help)

## What Atrium does

A mod is a set of files that changes Skyrim: new weather, new clothes, a new quest. Atrium keeps your mods in a **library** of its own. A **profile** is a list of the mods you want to play with. When you press **Deploy**, Atrium puts the files of these mods where Skyrim looks for them. **Purge** takes them out again.

What Atrium leaves alone:

- **Files that a mod replaces.** Atrium keeps the original and puts it back when the mod goes.
- **The archives you import.** Atrium makes its own copy.
- **Your other mod manager.** If you import from Mod Organizer 2 or Vortex, nothing changes there.
- **Your passwords.** Atrium never asks for your password for Steam or Nexus Mods.

<!-- limit: real-folder -->

> **In this version:** Atrium cannot put mods into your real Skyrim folder yet. You can do every step of this guide with an empty test folder instead.

## Start Atrium

You need Windows, and Skyrim Special Edition for PC. Start Skyrim once without mods first, so that it makes its own settings.

<!-- limit: installer -->

1. Atrium has no installer yet. Unpack the whole folder to a place of your choice, such as `C:\Atrium`. Keep its files together.
2. Double-click `atrium.exe`. Windows may warn you that it does not know the program.
3. The first screen shows where your Skyrim is. If it says **Not found**, press **Auto-find**, or press **Change** and choose the folder that has `SkyrimSE.exe` in it.
4. You can sign in to Nexus Mods here, or do it later.
5. Press **Start**.

You now have an empty profile called **Default**. The pages at the top of the left side are for all profiles. Those below the line belong to the profile that is open. The small symbol beside the name Atrium opens **Settings**.

## Sign in to Nexus Mods

Nexus Mods is the website that most mods for Skyrim come from. You need an account there. A free one is enough.

1. Open **Settings** > **Downloads**.
2. Next to **Nexus Mods**, press **Get a key**. Your browser opens your account page.
3. Your personal API key is at the bottom of that page. Copy it.
4. Paste it into the field in Atrium and press **Sign in**.

The key is like a password: do not show it to anybody. Atrium keeps it in the Windows Credential Manager, and **Sign out** deletes it.

<!-- limit: registration -->

> **In this version:** Atrium is not registered with Nexus Mods yet. That is why it needs your personal key, which is only meant for testing.

With a **Premium** account, Atrium downloads by itself. With a **free** account, you press the download button on Nexus Mods for each file, and Atrium does the rest.

## Install your first mod

Start with something small, such as new textures.

1. Open **Browse** and search for a mod. Press it to read what it does and what it needs.
2. Press **Install**. Atrium also gets the mods that it needs.
3. With a free account, a window with the page of the file opens. Sign in there once, then press the download button. The window closes when everything is there.
4. Some mods ask what you want. Choose, press **Next**, and **Install** at the end. If you are not sure, keep what is already chosen.
5. Open **Mods**. Your mod is in the list and says **Active**.

![Browse with a list of mods at the left and the page of one mod at the right](pictures/browse.png)

Did you download a mod with your browser? Open **Library**, press **Import** and choose the file, or drop it onto Atrium.

Press **Active** to switch a mod off, and **Disabled** to switch it on again. If two mods change the same file, the lower one in the list wins. **Conflicts** shows these and lets you choose another winner.

## Deploy and launch

![The page Mods with 24 mods, and Deploy with three changes](pictures/mods.png)

<!-- limit: real-folder -->

> **In this version:** Choose a test folder first. Make an empty folder on the same drive as the library of Atrium. Then open **Settings** > **Game** and press **Choose** next to **Deploy to**. Skyrim itself starts without your mods.

1. Press **Deploy** at the bottom left. The number beside it says how many changes are waiting. It then says **Deployed**.
2. If your Skyrim is from Steam, start Steam.
3. Press **Launch**. If something is not deployed yet, Atrium does that first.

Do this each time you change something: install or switch mods, press **Deploy**, then **Launch**. Close Skyrim before you deploy.

Add only a few mods at a time and look at the game in between. If something breaks, you then know which mod it was.

## When Problems says something

**Problems** looks through your mods after each change. It is red while something would stop Skyrim.

![The page Problems with four entries, each with a button](pictures/problems.png)

| Sign        | What it means                                                |
| ----------- | ------------------------------------------------------------ |
| Red cross   | **Stops Skyrim.** Put this right before you play.            |
| Orange sign | **Warning.** Something is probably wrong in the game.        |
| Light bulb  | **Hint.** Good to know. You can play without doing anything. |

1. Read the line. It says what is wrong and which mod it is about.
2. Press the button beside it, such as **Enable** or **Install**.
3. **Fix all** does everything that needs no choice of yours.
4. If you know better, **Hide** takes the line off the list.

Many mods need SKSE, a small program that gives Skyrim more abilities. It is not a normal mod: its files go beside `SkyrimSE.exe`. If you do not have it, **Problems** says so.

If Skyrim crashes, Atrium tells you. Press **Show report** for the likely causes and what you changed since the last good start. If nothing helps, **More** > **Find a broken mod** switches off half of your mods, asks you how the game was, and goes on until one mod is left. It does that in a copy of your profile.

## Profiles

With profiles you can have several different games, for example a small one with better pictures and a large one with new quests. They share the library, so a mod takes its space only once.

1. Open **Profiles** and press **New profile**.
2. Type a name. Under **Copy mods from**, choose a profile to start with, or **None**.
3. Press **Create**.
4. **Switch** opens a profile and deploys it right away.

Before you try something big, press **Duplicate** on your profile and try it in the copy.

A saved game remembers the mods that it was made with. Do not load it with a very different profile.

## Install a collection

A collection is a list of mods that somebody put together and tested with each other. It is the fastest way to a large game.

1. Open **Browse** > **Collections** and choose one. Read its page first.
2. Press **Install**.
3. Leave **Profile** on **New profile**, so your other mods stay as they are.
4. Choose the optional mods you want and press **Install**.
5. Atrium installs everything one after another. With a free account, you press the download button for each mod, so begin with a small collection.
6. When it is done, open its profile, look at **Problems**, and press **Deploy**.

**Pause** stops it, and **Resume** goes on, also after a restart. The page **Collections** shows how far it is and which mods are still missing.

![Collections on Nexus Mods in Browse](pictures/collections.png)

## Tools

Some mods need a program that does something with your files. You find these on the page **Tools**. Press the pin of a tool to have it above **Launch**. There is room for four, and the broom is one of them.

### Pandora

You need Pandora if a mod adds new animations. **Problems** then says **Animations need a tool**.

1. Install Pandora Behaviour Engine+ from **Browse**, like a mod.
2. Atrium asks whether to set it up. Press **Set up**, then **Deploy**.
3. Open **Tools** and press **Run** beside Pandora. Let it finish, then close it.
4. Atrium keeps what it made as a mod called Pandora Output, in place of the one from the last time. Press **Deploy** again.

Do this again when you add or remove mods with animations.

### BodySlide

BodySlide gives bodies and clothes the same shape. The **Outfit builder** below does the same without it, in one press. You need BodySlide only for the few outfits that the builder leaves for it, or to change a shape by hand. Install BodySlide and Outfit Studio from **Browse** and press **Set up** when Atrium asks.

### The four tools of Atrium

They are on the page **Tools** from the start. Press **Run** to open one.

| Tool               | What it does                                                 | What it needs                     |
| ------------------ | ------------------------------------------------------------ | --------------------------------- |
| **Outfit builder** | Makes the clothes of all your mods fit the body that you use | A body mod                        |
| **NPC clothing**   | Gives the people in Skyrim clothes from your mods            | Spell Perk Item Distributor       |
| **NPC looks**      | Gives them shapes, skins and tattoos from your mods          | RaceMenu and Address Library      |
| **Mod settings**   | Changes the settings of your mods while Skyrim is closed     | SkyUI, only for **In every save** |

Each has one main button that is enough for most people: **Build outfits**, **Dress everyone**, **Give everyone a look** and **Save**. After **Dress everyone** and **Give everyone a look**, press **Save and deploy**. You can change every detail, but you do not have to. Bodies, skins and clothes are for adults only. Children always stay as they are.

![NPC clothing with clothes from five mods, sorted by type](pictures/npc-clothing.png)

<!-- limit: tools -->

> **In this version:** Nobody has tried these four tools in the game yet. Try them in a copy of your profile first.

## Update your mods

1. Open **Library** and press **Check** next to **Updates**.
2. Press **Updates** to see the mods with a newer version.
3. Press **Update all**. For a single mod, right-click it and choose **Update**.
4. Look at **Problems**, then press **Deploy**.

Is the new version worse? Right-click the mod in **Mods**, choose **Versions**, and press **Use** beside the old one. Atrium keeps it until you delete it.

In the middle of a long game, update only what you need to. Some mods want a new game after an update, and say so on their page.

## Back to a game without mods

1. Close Skyrim.
2. Press the small button with the broom above **Launch**. It is called **Purge mods**.

Atrium takes out everything that it put there, and puts back the files that were there before. Your mods stay in the library, and **Deploy** brings them back.

<!-- limit: installer -->

To remove Atrium from your PC, purge first. Then press **Sign out** in **Settings** > **Downloads**, close Atrium and delete its folder. Your library is in `%LOCALAPPDATA%\studio.apotheotic.atrium`, unless you moved it. Deleting that folder deletes all your mods.

## Get help

- Point at a button to see what it does. A grey button says why it cannot be used.
- **Problems** and the report after a crash answer most questions.
- Ask on the page of a mod if only that mod is the trouble. Read its description first.
- If you think that Atrium is wrong, [open an issue on GitHub](https://github.com/apotheoticstudios/Atrium/issues). Say what you did, what you expected and what happened.
- Add a report: open **Logs** and press **Save report**. It leaves out names, folders and keys. You see all of it before it is saved, and Atrium sends it nowhere.

The [README](../README.md) describes every page in more detail.
