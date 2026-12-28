# Atrium

Atrium 0.5.0 is an offline desktop mod library for Skyrim Special Edition. Import ZIPs, organise profiles, resolve conflicts and try deployment without installing Skyrim. **Launcher** checks a saved profile against a demo folder or reads a copy of an installation. **Deployment** works with disposable folders only. On Windows, the **Run** box starts Skyrim, SKSE and your tools. Nobody has tried that on a Windows PC yet, and your mods do not reach the real game folder. Installer choices and Nexus downloads are still in development.

On macOS, double-click `Start-Atrium.command` after building. It opens the debug app if available, then falls back to the release app. The separate developer launcher `Start-Atrium-Team.command` runs two Claude Code sessions with editing and shell access. It uses your subscriptions and refuses a second run of the same assignment.

## Try the local library

1. Open **Library** and choose **Import ZIP**, or drop up to 32 ZIPs onto the app. Atrium suggests a name and version from the file name, including the ones Nexus Mods uses. Review them before importing. You can skip an archive, cancel the queue or drop more ZIPs while it is open.
2. Give two different ZIPs the same mod name and different version numbers to group them. Importing the same ZIP twice returns the existing version. It also repairs library files of that version that are missing or damaged.
3. Click a mod name to search its files and check its size, SHA-256 and saved profiles. **Inspect version** lets you browse other versions without changing a profile.
4. Select a version in the table, choose **Add**, then **Save changes**. In **Profiles**, clone your profile. In **Mod list**, choose a different version in the clone. Drag the handle to change priority, or focus it and press Alt with ↑, ↓, Home or End. Save, then reopen the app to check both selections.
5. Use **Library → Bookmarks → Save link** to keep a mod page or download URL. Atrium stores the full address locally. Use permanent links without secrets. **Open** sends that link to your browser.

Some mods come with an installer that asks which files you want. Their ZIPs have a `fomod` folder. The pages to choose from are still in development. They will suggest options that go with the mods in your profile. For now, Atrium imports every file of such a ZIP as it is, and some of them can end up in the wrong place. It never runs an installer.

Importing leaves profiles unchanged. Profiles share a single copy of each extracted file. To remove a version, first remove it from every profile and save. Disabled rows still use their versions. **Remove version** deletes Atrium’s ZIP copy and any files unique to it. Your original ZIP stays in place.

## Review conflicts

1. Add two mods that supply the same file. Open **Conflicts** and choose the **Conflicts** filter to see paths with different contents. **Identical** lists duplicate copies separately.
2. Select a file to see all providers and why one wins. Use **Use this file** to pick another provider or **Use mod order** to clear your choice.
3. Open **Priority rules** to change manual priority or make one mod load before another. Later mods win, unless you chose a specific file. Atrium shows the effective order and highlights loops that prevent saving. Rules follow version changes and pause for disabled mods. Disabling, replacing or removing a version clears choices tied to that version in your draft.
4. Save and choose **Compare folder**. Pick a disposable folder that represents Skyrim’s Data directory. Atrium checks the contents and shows additions, replacements, unchanged files and blockers. It writes nothing to that folder. Comparing a large library can take time while Atrium checks file contents.

For example, let Oak supply `Data/textures/stone.dds` and Snow supply `Textures/STONE.dds`. The files conflict. With Oak above Snow, Snow wins. Cloning the profile and reversing the order lets Oak win in the clone. These rules cover files only. Plugins have a load order of their own, and installer options are separate work.

## Try Launcher on a Mac

1. Save your profile. Choose **Launcher → Use demo → Run checks**. Atrium creates an empty Data folder under its own app data directory. Review the file counts, warnings and any blockers in the report. If a plugin needs a file that is missing, the report names both. The checks leave game files alone.
2. Choose **Use demo for deployment → Open Deployment**. This selects the test folder. Preview and confirm changes separately. Purge any existing deployment before switching targets.
3. For a read-only check of a Windows installation, choose **Change folder** or **Choose folder** and select the folder containing `SkyrimSE.exe` and `Data/Skyrim.esm`. **Detect in Steam** checks the folder that Steam registered on Windows, common Steam folders and libraries listed by Steam. Atrium reads the executable version and checks for `skse64_loader.exe`. It cannot verify SKSE compatibility yet. **Forget** clears the game path and leaves the test deployment and its files intact.

### Keep separate files for each profile

In **Launcher → Profile folders**, choose **Import** on a row and select a folder containing the files. The **Saves** row accepts `.ess` and `.skse`. The **INI files** row accepts `Skyrim.ini`, `SkyrimPrefs.ini` and `SkyrimCustom.ini`. The **Plugin lists** row accepts `plugins.txt` and `loadorder.txt`. Put these files directly in the chosen folder. Only **Tool output** includes subfolders.

Atrium skips identical files. A name clash with different contents stops the import. Use the folder icon to view your copies. If a row says **Blocked**, open its folder, remove or rename the file it describes and try again. The other rows keep working. **Export** creates a new folder inside the destination. Cloning a profile copies its `plugins.txt`, which holds the load order. The other private folders start empty. Deleting a profile leaves its files under `skyrim-se.library/profiles/<id>`. These are offline copies. Skyrim still uses its own saves and settings.

If an import stops, choose the same folder to retry. Keep your source files. Atrium flushes each save, INI and plugin list to disk. It lets the operating system finish writing generated tool output in the background, so a power loss can affect recent copies.

**Tools → Add tool** registers a local application. **Open** starts it in its own folder after you confirm its path. Windows programs only run on Windows and Mac apps only on a Mac. Skyrim and SKSE are not tools, because they need the launch checks. Removing a shortcut leaves the original app in place.

## Deploy to a test folder

Use a disposable local folder. Keep other apps from modifying it while Atrium works. Backups restore file contents only. They do not preserve timestamps, permissions, attributes such as read-only and hidden, or Windows alternate data streams. On Windows, use a folder on an NTFS drive.

1. Save your profile, open **Deployment** and choose a test folder that represents the contents of Data. Keep it separate from the Atrium library and your game.
2. Choose **Preview deploy**. Check additions, replacements, removals and restores. Search by path or mod name, filter the list or turn on **Full hashes**. Confirm **Apply** to write files. A big mod list takes a while. The page shows how far it is. **Cancel** stops a preview at any time, and a deployment until its files start to move. The folder is then exactly as it was.
3. Select another saved profile. **Preview switch** shows what will change. Atrium keeps the first original across switches. **Preview purge** restores those originals and removes managed additions. Files Atrium never managed stay in place.
4. If another program edits or deletes a managed file, Atrium blocks the operation. Keep that change to stop managing the path. If there are several, **Keep all** settles them with one confirmation. An operation that removes a file needs no decision if that path is already how Atrium found it. To use that path again, review **Manage again**, or **Manage all**, and confirm. The next deployment takes the file then present as its new original.
5. The window stays open until a running deployment has finished. If one stops partway anyway, such as in a power cut, reopen Atrium and review **Recovery**. Confirm recovery to undo the interrupted changes. If some files hold unexpected contents, the list then shows only those. In that case, save a copy of your edits elsewhere before restoring the expected files and retrying. Keep your database, library and target folder together until recovery finishes.
6. If the test folder was moved or replaced, put it back and choose **Reload status**. If it is gone for good, choose **Stop using this folder**. Atrium forgets that deployment and any unfinished recovery, changes no files and keeps the backups. It cannot restore originals in that folder afterwards.

Leave enough free space for backups and staged copies. The library keeps verified backups of your original files after purge. The app does not run files from mods.

## Mod Organizer

**Mod Organizer** puts your profile, mod list, files and library on one page, laid out like Mod Organizer 2.

1. The left side holds the profile, the mod list and its search box. Turn mods on, reorder them and change versions as you would in **Mod list**. Both pages share the same unsaved changes. The **Conflicts** column counts the files each mod wins and loses. It updates before you save.
2. Select a mod to see its conflicts. It overwrites the green mods, and the red mods overwrite it.
3. **Plugins** and **Archives** list the plugin and BSA files that win, and the mod each one comes from. **Data** lists every file. Pick one to choose a different winner. **Downloads** is your library. Drop ZIPs anywhere on the page to import them.
4. Drag the handle at the bottom corner of the mod list to resize the two sides. They stack in a narrow window.

This page does not set plugin load order, look inside BSA archives, sort with LOOT or manage saves yet.

### Run Skyrim and tools

1. In **Launcher**, choose your Skyrim folder and add your tools.
2. In **Mod Organizer**, choose SKSE, Skyrim or a tool in the box above the tabs. Choose **Run** and confirm. If your copy of Skyrim is from Steam, start Steam first.

Skyrim starts with the files that are already in its folder. Atrium does not put your mods there yet. Skyrim and SKSE only start on Windows, and only while no launch check fails. Save your changes first, because the checks use the saved profile. The last check compares every file, which can take minutes with a big mod list. Tools start without these checks.

## Formats and storage

Use standard, unencrypted ZIPs with Store or Deflate compression. Atrium rejects ZIP64 archives, links, dangerous or conflicting paths and excessive expansion. It supports up to 50,000 entries, a 32 MiB central directory, archives and individual files under 4 GiB, and 8 GiB total extracted data. Files over 16 MiB must expand by at most 1,000 times. Leave space for both the archive and its extracted contents during import. Atrium never runs files from an archive.

A new library starts with an empty **Default** profile. Atrium keeps the SQLite catalogue in `skyrim-se.sqlite3` and the files in `skyrim-se.library`. Both are in `%LOCALAPPDATA%\studio.apotheotic.atrium` on Windows and `~/Library/Application Support/studio.apotheotic.atrium` on a Mac. A library that is already in `%APPDATA%\studio.apotheotic.atrium` stays there. Purge any test deployment before moving your workspace. Quit the app and back up both together. Include the adjacent `skyrim-se.demo` folder if you want to keep your test data. The Phase 1 sample database `sample-skyrim-se.sqlite3` stays separate.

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
npm test
npm run tauri -- build --debug --no-bundle --ci
```

On macOS replace `--no-bundle` with `--bundles app` to create a local app. The Rust example named bridge is a test transport. UI tests run actions against separate temporary SQLite databases with a fresh process for each command. The application only uses Tauri IPC.
