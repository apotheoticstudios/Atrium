# Atrium

Phase 1 is an offline desktop workspace for Skyrim Special Edition profiles. All 12 mods and 14 versions are sample metadata. This build does not import archives, deploy files, start Skyrim or connect to Nexus.

Open the built macOS app in `target/debug/bundle/macos/Atrium.app`. The developer collaboration script `Start-Atrium.command` requests new Claude code proposals and can consume subscription usage. It is separate from the app.

## Try it

1. In **Profiles**, clone Northern Wilds and give the copy a new name.
2. In **Mod list**, switch Aether Skies to 1.8.0. Drag its handle or focus it and press Alt + Down. Disabled mods keep their positions.
3. Choose **Add mods**, add a sample from the library and select **Save changes**. Quit and reopen. The copy should still be selected with its chosen versions and order.
4. Select Northern Wilds. Its copy of Aether Skies should still be 2.4.1.

Save or discard drafts before leaving the selected profile. Profile operations and settings save immediately. The first launch seeds the database once, so deleting the last profile leaves an empty profile list. The local database is `sample-skyrim-se.sqlite3` inside the platform app data directory for `studio.apotheotic.atrium`.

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
