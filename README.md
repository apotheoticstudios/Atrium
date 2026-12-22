# Atrium

Atrium 0.3.0 is an offline desktop mod library for Skyrim Special Edition. Import ZIPs, organise profiles and preview file conflicts without a game installation. Deployment, launching Skyrim, installer choices and Nexus downloads are later phases.

On macOS, open `target/debug/bundle/macos/Atrium.app` after building. The separate developer script `Start-Atrium.command` runs two Claude Code sessions with file editing and shell access. It uses your subscriptions. Only run it when you intend to start development work.

## Try the local library

1. Open **Library** and choose **Import ZIP**, or drop up to 32 ZIPs onto the app. Review each name and version before importing. You can skip an archive or cancel the queue.
2. Give two different ZIPs the same mod name and different version numbers to group them. Importing the same ZIP twice returns the existing version.
3. Click a mod name to search its files and check its size, SHA-256 and saved profiles. **Inspect version** lets you browse other versions without changing a profile.
4. Select a version in the table, choose **Add**, then **Save changes**. In **Profiles**, clone your profile. In **Mod list**, choose a different version in the clone. Drag the handle or focus it and press Alt + Down to change priority. Save, then reopen the app to check both selections.
5. Use **Library → Bookmarks → Save link** to keep a mod page or download URL. Atrium stores the full address locally. Use permanent links without secrets. **Open** sends that link to your browser.

Importing leaves profiles unchanged. Profiles share a single copy of each extracted file. To remove a version, first remove it from every profile and save. Disabled rows still use their versions. **Remove version** deletes Atrium’s ZIP copy and any files unique to it. Your original ZIP stays in place.

## Review conflicts

1. Add two mods that supply the same file. Open **Conflicts** and choose the **Conflicts** filter to see paths with different contents. **Identical** lists duplicate copies separately.
2. Select a file to see all providers and why one wins. Use **Use this file** to pick another provider or **Use mod order** to clear your choice.
3. Open **Priority rules** to change manual priority or make one mod load before another. Later mods win, unless you chose a specific file. Atrium shows the effective order and highlights loops that prevent saving. Rules follow version changes and pause for disabled mods. Disabling, replacing or removing a version clears choices tied to that version in your draft.
4. Save and choose **Compare folder**. Pick a disposable folder that represents Skyrim’s Data directory. Atrium checks the contents and shows additions, replacements, unchanged files and blockers. It writes nothing to that folder. Comparing a large library can take time while Atrium checks file contents.

For example, let Oak supply `Data/textures/stone.dds` and Snow supply `Textures/STONE.dds`. The files conflict. With Oak above Snow, Snow wins. Cloning the profile and reversing the order lets Oak win in the clone. These rules cover files only. Plugin record order and installer options are separate work.

## Formats and storage

Use standard, unencrypted ZIPs with Store or Deflate compression. Atrium rejects ZIP64 archives, links, dangerous or conflicting paths and excessive expansion. It supports up to 50,000 entries, a 32 MiB central directory, archives and individual files under 4 GiB, and 8 GiB total extracted data. Files over 16 MiB must expand by at most 1,000 times. Leave space for both the archive and its extracted contents during import. Atrium never runs files from an archive.

A new library starts with an empty **Default** profile. Atrium keeps the SQLite catalogue in `skyrim-se.sqlite3` and the files in `skyrim-se.library` under the app data directory for `studio.apotheotic.atrium`. Quit the app and copy both together for a backup. The Phase 1 sample database `sample-skyrim-se.sqlite3` stays separate.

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
