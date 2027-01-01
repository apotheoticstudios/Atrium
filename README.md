# Atrium

**New to modding? Start with the [beginner’s guide](docs/guide.md).** It goes from the first start to a game with mods, and back again. This page describes everything in more detail.

Atrium 0.5.0 is a desktop mod library for Skyrim Special Edition. Import archives, find mods on Nexus Mods, organise profiles, resolve conflicts and try deployment without installing Skyrim. Everything but Nexus Mods works offline. **Deploy** works with disposable folders only, so your mods do not reach the real game folder yet. On Windows, Atrium starts Skyrim, SKSE and your tools. That was only tried in a virtual machine so far. Nexus Mods is a test version that uses your personal API key. A button that cannot do its work yet is greyed out and says why when you point at it.

On macOS, double-click `Start-Atrium.command` after building. It opens the debug app if available, then falls back to the release app. The separate developer launcher `Start-Atrium-Team.command` runs two Claude Code sessions with editing and shell access. It uses your subscriptions and refuses a second run of the same assignment.

## Import mods

1. **Import** in **Library** takes ZIP, 7z, RAR and self-extracting EXE archives. You can also drop up to 32 of them onto the app. Atrium installs them into the library and the open profile, one after another. Name, version, author and category come from Nexus Mods, or from the file name. **Edit** in **Mods** changes them. The corner of the window shows how far it is, and you can cancel each mod there or drop more.
2. Only a mod with a FOMOD installer asks you something. Atrium then shows its pages and marks the options that go with the mods in your profile. Only the files you choose are imported. Atrium never runs a script from a mod. For an archive with one of the older script installers, Atrium goes by the names of the folders, and some files can end up in the wrong place.
3. Give two different ZIPs the same mod name and different version numbers to group them. A new version takes the place of the old one in the profile, and the old one stays in the library. Importing the same ZIP twice returns the existing version. It also repairs library files of that version that are missing or damaged.
4. Select a mod to add it to profiles or to change its version there. **Delete** also takes the mod out of every profile that uses it, and names those before it does. It deletes Atrium’s ZIP copy and any files unique to it. Your original ZIP stays in place. **Clean up** does the same for old versions and unused mods, one by one or a whole group at once. **Delete all unused mods** in the menu of a mod opens it with every mod ticked that no profile has. A mod from Nexus Mods has its picture at the top.
5. **Versions** lists the versions in your library and all that Nexus Mods still has, the newest first. **Other files on its page** has the rest, such as patches. **Use** switches the open profile to a version, and **Install** gets one that you do not have. In **Mods**, right-click a mod and choose **Versions** for the same list. The mod keeps its place, whether it is active, and its rules. Files that you chose by hand in **Conflicts** stay with the old version.

Profiles share a single copy of each extracted file.

## Browse Nexus Mods

**Browse** shows the mods for Skyrim Special Edition. Looking around needs no account. Search, choose an order or open **Filters**, or paste the link of a mod into the search field. Adult mods are shown. **Settings** has a switch that hides them. Atrium does not use your account to look around, so the content settings of your account only count on the website. Links that you saved in an earlier version are under **Saved links**. If the library has a mod that is not on in the open profile, **Enable** turns it on.

The guide shows how to [sign in](docs/guide.md#sign-in-to-nexus-mods). Atrium checks your key with Nexus Mods and keeps it in the Windows Credential Manager, or in the Keychain on a Mac. **Sign out** deletes it.

**Install** on a mod gets its main file with the mods that it requires and that you do not have yet. With a Premium account, all of that happens inside Atrium. **Files** has the other files.

The page of a mod lists what it needs and what is optional. Nexus Mods does not tell the two apart, so Atrium goes by the note of the author, such as “optional” or “only for the patch”. It only installs what is needed. If it cannot tell, the page says **Check this one**, and you decide.

Sometimes one of several mods is enough, such as a skin for CBBE and the same one for BHUNP. The page then says **Choose one**. Atrium looks at the mods that are on in your profile and picks the right one, with the reason: “Recommended: you use CBBE”. If nothing says which one is right, you pick it before you install. **Problems** recommends the same if such a mod is missing later.

If a mod requires more than ten others, Atrium asks first. If it has several main files that would all do, you choose one.

Many mods have a file for each version of Skyrim. Atrium reads the names and descriptions of the files and takes the newest one for your version, also for the mods that are required. If only an older version of the mod or an optional file is for your Skyrim, it takes that and says so. If the author only names other versions of Skyrim, Atrium installs nothing and shows the files, where **For another Skyrim** marks those that do not fit. Not every author says it, so **Problems** also checks the SKSE plugins themselves. **Get the right file** there replaces one that is for another Skyrim, without a download if the library has the right one.

Atrium does not install what a mod only requires for another Skyrim. Pages for Skyrim VR count as optional, and Backported Extended ESL Support is part of Skyrim since 1.6.1130. If a required mod only has files for other versions, Atrium leaves it out and says so. If the library only has a required mod in a version for another Skyrim, Atrium gets the right one. Some mods, such as Engine Fixes, need a second file called Preloader, which comes along.

With a free account, **Install** opens the page of the file in a window of Atrium, where you sign in to Nexus Mods once. Press the download button there and wait as always. Atrium installs the file, goes to the page of the next one and closes the window after the last. If you close it earlier, **Open page** in the corner of Atrium goes on.

Without an account in Atrium, or after **Use my browser**, the pages open in your browser, one after another. Choose **Manual download** there, then **Choose file** in the corner of Atrium. On Windows you can set **Nexus links** to **Atrium** in **Settings**. **Mod manager download** on the website then starts the download in Atrium, also with a free account that you are signed in with. Set it back to **Other**, and the links open in the program that had them before.

### Downloads and updates

- **Downloads** shows how fast files arrive, what is on its way, and what you downloaded before. Five files download at once and the others wait. **Downloads at once** in **Settings** changes that to between 1 and 10. Pause, resume or cancel each download, or try again after an error. A download goes on where it stopped, also after a restart. Past ones have **Install**, **Reinstall** or **Download**, whatever they need. **Install all** installs all new files, and **Clear list** never deletes a file that is not in the library yet. You can paste a link of **Mod manager download** at the top.
- **Check** next to **Updates** asks Nexus Mods about every mod in the library whose page is known. **Library** and **Mods** then show the newer version beside yours, unless its author says that it is for another version of Skyrim. The guide shows how to [update](docs/guide.md#update-your-mods).
- If Atrium does not know the page of a mod, open it in **Library**. **Find** looks for the exact file on Nexus Mods, or paste the link to its page. **Page** changes a wrong one.
- **Endorse** and **Track** do that on Nexus Mods with your account.

A personal key is only for you and for testing. Do not share it.

### Other websites

**Settings** > **Downloads** > **Browse platforms** adds a website by its address. **Open site** in **Downloads** then opens it in a window of its own. A zip, 7z or rar that you download there goes into the open profile. A card in the corner of the window and its button in the taskbar show how far it is. **Open page** in **Library** leads back to where it came from. If a mod in **Browse** requires something from another website, **Open site** opens that page the same way. Links to other websites open in your browser. The bar above the website has **Back**, **Forward** and **Reload**, and says which site you are on. Alt+←, Alt+→ and F5 do the same. The windows stay signed in after a restart, until you choose **Sign out of all sites**. The websites have no access to Atrium, and Atrium never presses anything there.

### Collections

- **Browse** > **Collections** lists the collections on Nexus Mods. **Install** asks once for the profile, new or one that you have, and for the optional mods. **Collections** > **Add from a link or file** does the same for an address or a file, which you can also drop there. A dot next to **Collections** in the sidebar means that one is not finished, for example after a restart. **Resume** goes on with it.
- Atrium then downloads and installs everything by itself, with the choices of the collection, while you do something else. **Pause** stops it, and **Resume** goes on, also after a restart. With a free account, the pages of the mods open one after another.
- Press a collection to see every mod in it: its version, its size and what your profile has of it. **Back**, Escape or Alt+← leads back to where you were. **Missing** has the mods that Atrium cannot get alone, such as those from another website, each with the reason and a button. The other mods go on without them. **Changed** has those that you turned off, removed or use in another version, and **Optional** those that you can do without. **Browse** shows the same list before you install a collection, under **Mods**.
- **Remove** takes a collection and its mods out of the profile. Mods that another collection there has too stay, and the library keeps them all. You can also keep the mods in the profile.
- **Update** installs a newer revision and puts it into the profiles that have the old one. Your own changes there stay. **Undo all** on the page of the collection takes them back.
- **Export** saves the open profile as a collection for others. Only include files that you may share.

### Mod Organizer 2 and Vortex

**Settings** > **Import** copies the mods of a Mod Organizer 2 instance with the profiles that you choose, or the mods of Vortex with what it deployed last. Choose the folder of the instance, or the staging folder of Vortex. The mods take their space twice, and nothing changes in the other manager.

### Backups

Atrium copies its catalogue once a day: mods, profiles and choices, but not the files of mods. **Settings** > **Back up** does it now, and **Restore** brings one back. Atrium restarts for that. What you deployed stays in the folder, and **Purge** still puts back what was there before.

## Arrange a profile

Changes save themselves. **Undo** or Ctrl+Z takes back the last ones until you close Atrium or switch profiles. Ctrl+F goes to the search of a page or window.

1. **Mods** lists the mods of the open profile. Choose **Active** or **Disabled** to switch one. Drag the handle to change the order, or focus it and press Alt with ↑, ↓, Home or End. Right-click a mod for its details, or to remove it from the profile. **Disable all dependants** there turns off every active mod that needs it, directly or through another mod. It goes by what Nexus Mods lists as required, by **Needs** in the details, and by the plugins. **Edit** changes its name, author and category, marks it and keeps a note with it, for all profiles. **Reinstall** opens its installer again, so that you can choose other options. **New section above** puts a heading in the list. Drag a heading to move its mods along, click it to close it, and right-click it to rename or remove it. The **Changes** column shows what is different from the last deploy.
2. **Conflicts** is red while two mods have the same file with different contents and you have not chosen a winner. Choose the mod that wins in each row. **Use mod order** lets the lower mod win everywhere. **Files** has the folders of all these files. Each folder opens to show the ones inside it, and says how many files below it have no winner yet. There you can let another mod win a single file, or a whole folder with every file below it that has a winner. Until you choose, the lower mod in the list wins. A choice stays when you change the version of a mod, and ends when the mod leaves the profile. A choice for a single file belongs to one version. **Archives** shows which mod wins the files that are inside BSA archives. The load order decides about those, and files outside of archives always win.
3. **Plugins** shows the load order, the full and light plugin counts, and which plugins miss something. Turning off a plugin also turns off those that need it. **Sort** asks LOOT for an order and shows what would move. Nothing changes until you choose **Apply sorted order**. **Rules** and **Groups** add your own wishes, for all profiles or for one alone. **Update masterlist** gets the newest list of LOOT. LOOT needs your Skyrim folder. **Back up** gives the present state of the profile a name, and **Restore** brings back an earlier one with its mods, rules and load order.
4. **Problems** lists what stops Skyrim, what is probably wrong and what is good to know, with a button that puts it right where there is one. The list fills itself after each change, and **Problems** in the sidebar is red while something stops Skyrim. The categories at the left, such as **Plugins** and **Requirements**, show how many there are and how bad the worst is. **Fix all** turns on, updates and installs everything that helps, as far as no choice is needed. **Hide** takes a problem off the list, and **Hidden** shows it again. If you are signed in to Nexus Mods, Atrium asks there what new mods need, and **Check requirements** asks about all of them again. To set that yourself, open the details of a mod and choose **Needs**. **Find a broken mod** turns off half of the mods in a copy of the profile and asks after each start of Skyrim whether the problem is still there, until one mod is left. **Check library files** reads the whole library again, and **Check Skyrim’s folder** compares it with the list of Steam. They are under **More**.
5. **Open folder** in the menu of a mod shows its files in `Mods` in the library, in a folder with its name. You can edit them there. Atrium then asks whether to keep the changed file, as a mod of its own that you can turn off, or to use the original one. Files that no archive in the library has are read-only, so copy them to change them. `Mod archives` has the archives with their names. All of this takes no extra space, and Atrium makes it again if you delete it.
6. **Profiles** makes, copies, renames and deletes profiles, and gives each one a picture. **Switch** opens another profile and deploys it right away. If that takes a moment, a screen shows how far it is. **Cancel** keeps the new profile open and leaves the game folder as it was. If something is in the way, such as a running Skyrim, the profile opens and a message says why it is not deployed yet. Without a folder to deploy to, it only opens. A copy has its own mods, order and winners. **Open folder** in the menu of a profile shows its saves, settings and the files of its tools, in a folder with the name of the profile. **Export** shows the mod list as text, a table or JSON, to copy it or save it as a file.

For example, let Oak supply `Data/textures/stone.dds` and Snow supply `Textures/STONE.dds`. The files conflict. Copy the profile and choose Oak in one and Snow in the other.

### Keep separate files for each profile

Choose **Edit** on a profile, then **Import** on a row and a folder containing the files. **Saves** accepts `.ess` and `.skse`. **INI files** accepts `Skyrim.ini`, `SkyrimPrefs.ini` and `SkyrimCustom.ini`. **Plugin lists** accepts `plugins.txt` and `loadorder.txt`. Put these files directly in the chosen folder. Only **Tool output** includes subfolders.

Atrium skips identical files. A name clash with different contents stops the import. **Show** opens the folder with your copies. If a row has a problem, open its folder, remove or rename the file it describes and try again. **Export** creates a new folder inside the destination. Copying a profile copies its `plugins.txt`, which holds the load order. The other private folders start empty. Deleting a profile leaves its files under `skyrim-se.library/profiles/<id>`. These are offline copies. Skyrim still uses its own saves and settings.

On the active profile, **Saves** lists its saved games with the plugins that each one misses now, and **Turn on** enables the mods that have them. You can copy saves to another profile or remove them. **INI files** opens the settings of all three files to search, change and add them.

If an import stops, choose the same folder to retry. Keep your source files. Atrium flushes each save, INI and plugin list to disk. It lets the operating system finish writing generated tool output in the background, so a power loss can affect recent copies.

## Deploy to a test folder

Use a disposable local folder. Keep other apps from modifying it while Atrium works. Backups restore file contents only. They do not preserve timestamps, permissions, attributes such as read-only and hidden, or Windows alternate data streams. On Windows, use a folder on an NTFS drive.

1. In **Settings**, choose a folder next to **Deploy to** that represents the contents of Data, or, on a Mac, choose **Use demo** to let Atrium make an empty one. Keep it separate from the Atrium library and your game, but on the same drive as the library. Otherwise Atrium offers to move the library. Purge before you change it.
2. Choose **Deploy**. Atrium links the files of your mods into the folder, so they take no extra space there. Settings such as INI files are real copies, and so are files that have no archive in the library: those from Mod Organizer 2, Vortex or a tool. The button shows how many changes are not deployed yet, or a dot if Atrium cannot count them, and is greyed out when there are none. A big mod list takes a while, and the button shows how far it is. Press it again to cancel, which works until files start to move. The folder is then exactly as it was.
3. Switch to another profile to replace the first one. Atrium deploys it by itself. Atrium keeps the first original of every file across switches. The first small button above **Launch** purges. That restores those originals and removes what Atrium added. Files Atrium never managed stay in place.
4. Settings that a mod saves while you play, in `SKSE/Plugins` or `MCM`, stay with the profile, also after an update of the mod or a purge. To go back to those of the mod, delete the file in the game folder and deploy. If something changed or deleted another deployed file, Atrium asks before it changes anything. After **Deploy** or **Launch**, choose **Keep the changed file** to make a mod of it, or **Use the original file** to put the one of the mod back. Atrium then keeps a copy of the changed file in the backups of the library. When the mod is off or deleted, or after a purge, the file from before the mod is back. An edit to a linked file changes the library too, so Atrium unpacks that file from the mod's archive again. A purge leaves such a file where it is after you choose **Purge the rest**, and the next deploy asks about it again.
5. The window stays open until a running deployment has finished. If one stops partway anyway, such as in a power cut, Atrium undoes it at the next start. If that fails, it says which files are in the way. Save a copy of your edits to them elsewhere, then choose **Try again**. Keep your database, library and target folder together until then.
6. If the test folder was moved or replaced, put it back and choose **Try again**. If it is gone for good, choose **Stop using it**. Atrium forgets that deployment, changes no files and keeps the backups. It cannot restore originals in that folder afterwards.

Leave enough free space for backups and the files that are copied. The library keeps verified backups of your original files after purge.

## Run Skyrim and tools

1. The Skyrim folder in **Settings** contains `SkyrimSE.exe` and `Data/Skyrim.esm`. **Auto-find** looks in the folder that Steam registered on Windows, common Steam folders and the libraries listed by Steam.
2. **Launch** deploys the profile first if it has to. Without a folder to deploy to, you can choose one or launch without mods. Atrium uses SKSE if it is there. It does not start an SKSE that is made for another version of Skyrim. If your copy of Skyrim is from Steam, start Steam first.
3. In **Tools**, choose **Add tool** to register a program. The pin of a tool puts it above **Launch**. There is room for four, and **Purge mods** has one of them at first. When a mod with Pandora, FNIS, Nemesis or BodySlide goes into a profile, Atrium asks whether to set it up. Such a tool is only in the list while its mod is on, and it runs once the mod is deployed. **Edit** changes the name and the command line. Known tools come with the one they need, and Atrium fills in the folders for `{game}`, `{data}`, `{plugins}` and `{output}`. Removing a tool leaves the program itself in place.
4. SSEEdit and DynDOLOD, which has TexGen with it, are programs and not mods. Install their archive like a mod, and Atrium asks whether to set them up. Each version gets its own folder in `Atrium Tools`, at the top of the drive that has your library. If that place does not work, you choose another one. No profile gets them as a mod. A new version goes into a new folder, and the old one stays. DynDOLOD needs DynDOLOD Resources SE, DynDOLOD DLL NG, the Visual C++ Redistributable and the .NET Desktop Runtime 10. **Tools** says which one is missing. Run TexGen first and deploy, then run DynDOLOD. Atrium makes a mod of what each of them wrote.

Skyrim starts with the files that are already in its folder. Atrium does not put your mods there yet. Skyrim and SKSE only start on Windows, and only while no check fails. The checks compare every file, which can take minutes with a big mod list. Tools start without these checks. Windows programs only run on Windows and Mac apps only on a Mac.

**Runs** in **Logs** lists the last runs and deploys. Open one to give it a note, to see its files, and to see everything that ever happened to one of them. Entries without a note go after 180 days.

When Skyrim or a tool ends badly, Atrium says so. **Show report** has the likely causes, the crash log and what changed since the last run that went well. Correct **Result** if Atrium guessed wrong, because later runs are compared with the good ones. Under **Files**, **Make a mod** puts what a tool wrote into the library as a mod of its own. If a program stays open in the background, **Stop waiting** in **Tools** lets it go on by itself.

**Logs** shows what Atrium did and what went wrong, mixed with the logs of LOOT, SKSE, Papyrus and crashes. **Details** has every step of Atrium with its error codes. **Save report** puts together what somebody who helps you needs to know. It leaves out names, folders and keys, and you see all of it before it is saved. Atrium sends it nowhere.

**Solved problems** in **Settings**, **App** is off at first. Turn it on, and Atrium writes a short file each time that you solved a crash or a problem yourself: the error, what you changed, and the versions of Skyrim, SKSE and the mods. Names, folders and keys are left out. A crash counts as solved after at least three good runs. Under **Send to GitHub** you can enter a repository and a token that may write its issues. Atrium then makes an issue from each file and deletes the file. Whoever can open that repository can read them, so choose a private one if you do not want that. Without a repository, nothing is sent.

### Bodies, clothes and settings

Four tools of Atrium itself are in **Tools** from the start. None of them has been tried in Skyrim yet. The guide says [how to use them](docs/guide.md#the-four-tools-of-atrium).

- **Outfit builder** builds the clothes and armour of all your mods for the body that you use, such as 3BA or HIMBO. A few of them can need BodySlide.
- **NPC clothing** gives people clothes from your mods. It needs Spell Perk Item Distributor.
- **NPC looks** gives people shapes, skins and tattoos from your mods. It needs RaceMenu.
- **Mod settings** changes the settings of your mods while Skyrim is closed. **In every save** sets them in all your saves. It needs SkyUI.

Bodies, skins and clothes are for adults only. Children always stay as they are.

## Formats and storage

Use unencrypted ZIP, 7z or RAR archives in one part. An EXE works if it is a self-extracting 7z or RAR archive. Atrium takes the files out and never runs it. RAR and a few rare kinds of compression need 7-Zip, or the `tar` that Windows 10, Windows 11 and macOS come with. Atrium rejects links, dangerous or conflicting paths and excessive expansion. A mod can be as large as your drive allows, with up to 500,000 files. Files over 16 MiB must expand by at most 1,000 times. **This version updates your library, and older versions of Atrium cannot open it afterwards.** Atrium first copies its catalogue to `skyrim-se.backups`, and keeps a copy of each of the last seven days with changes. Those copies hold no mods.

Leave space for both the archive and its extracted contents during import. On Windows, Atrium checks the free space before each long copy. Atrium never runs files from an archive.

A new library starts with an empty **Default** profile. Atrium keeps the SQLite catalogue in `skyrim-se.sqlite3` and the files in `skyrim-se.library`. Both are in `%LOCALAPPDATA%\studio.apotheotic.atrium` on Windows and `~/Library/Application Support/studio.apotheotic.atrium` on a Mac. A library that is already in `%APPDATA%\studio.apotheotic.atrium` stays there. To put the files on another drive, choose **Move** next to **Library** in **Settings**. Atrium copies and checks every file there and then restarts. If that drive is missing later, Atrium asks where the library is. If the catalogue is damaged, it offers its copies instead of opening. To back everything up yourself, quit the app and copy both together. A download waits in the folder `downloads` of the library until it is imported. Older versions used `nexus-downloads` beside the catalogue, which you can delete. Include the adjacent `skyrim-se.demo` folder if you want to keep your test data. The Phase 1 sample database `sample-skyrim-se.sqlite3` stays separate.

## Development

Use Node.js 24 or newer, stable Rust, and the platform Tauri prerequisites. Use Xcode command line tools on macOS or MSVC build tools and WebView2 on Windows. From the project root run the following.

```sh
npm ci
npm run desktop
```

The frontend depends on native IPC. A browser tab on the Vite port alone has no database. If using the local development cache created by the team launcher on macOS, run `export PATH="$HOME/.cargo/bin:$PATH" CARGO_HOME="$PWD/.local/cargo"` in that shell before running the build commands.

## Checks and packaging

```sh
npm run build
cargo fmt --all --check
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked
cargo clippy --all-targets --locked -p atrium-clothing -p atrium-looks -p atrium-outfits -p atrium-plugins -p atrium-settings -- -D warnings
npm test
npm run tauri -- build --debug --no-bundle --ci
```

GitHub tests Atrium on Windows only, for a pull request or when somebody [starts a run](DEVELOPMENT.md#tests-and-builds-on-github). So run these commands yourself before you push. A run that was started keeps its Windows build for five days. Open it under **Actions** and download `atrium-windows`. It is a folder with Atrium and the programs of its own tools, so keep its files together.

On macOS replace `--no-bundle` with `--bundles app` to create a local app. The Rust example named bridge is a test transport. UI tests run actions against separate temporary SQLite databases with a fresh process for each command. The application only uses Tauri IPC.

## Licence

Atrium is under the [GNU General Public License, version 3](LICENSE), because it uses [libloot](https://github.com/loot/libloot) for LOOT's sorting. If you hand out a copy, it has to stay under that licence and come with its source code. The list of LOOT is in the public domain (CC0). The fonts in `public/fonts` have their own licence beside them.
