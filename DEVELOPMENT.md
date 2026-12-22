# Atrium development plan

Target Windows and Skyrim Special Edition first. Build on macOS against synthetic files. Verify deployment, tools and launching on Windows before calling them supported. Proposed stack: Tauri 2, Rust, SQLite, React and TypeScript. No hosted Atrium service or mandatory Atrium account.

## First demonstration

Import two local archives containing the same texture. Create profiles A and B. Drag the second mod above the first in B. Show which texture wins in each profile and why. Preview, apply to a disposable directory, switch back, then purge. The original files must match their initial hashes. Deleting B must leave A usable. Run the demo offline.

## Work order

| Stage | Codex | Claude 1 | Claude 2 | Exit test |
|---|---|---|---|---|
| 0. Design | Own contracts and fixtures | Review storage and recovery | Review user flows and accessibility | Resolve both reviews and freeze contract v1 |
| 1. Foundation | Scaffold desktop app, CI and typed commands | Implement SQLite migrations and profile references | Build profile picker, library and mod list with fixtures | Restart preserves selections and pinned versions |
| 2. Local library | Validate archive inputs and connect UI | Extract ZIP to temp, hash, deduplicate and publish | Add drop zone, bookmarks, import progress and cancellation | Duplicate import stores one payload. Reject traversal, links and oversized expansion without residue |
| 3. Conflict preview | Implement ordering and explanations | Index paths and compute filesystem changes | Build priority editor, file winners and preview | First demo passes through preview. Cycles block apply and show a path |
| 4. Deployment | Integrate apply, switch and purge | Implement journal, backup and recovery | Display external changes and recovery choices | Full demo passes including simulated interruption after each write |
| 5. Skyrim | Detect game, edition and runtime. Add launch and tool registry | Isolate saves, INIs, plugin lists and generated outputs | Build setup wizard, tool dashboard and launch checks | Windows test switches two profiles without cross-writing saves or settings |
| 6. Modding tools | Integrate LOOT and match SKSE to runtime | Add 7z, FOMOD variants and tool output capture | Add installer choices, plugin order and missing master details | Different choices from one archive coexist. A missing master blocks launch with a remedy |
| 7. Nexus | Verify API, authorisation, attribution, download and distribution rules before live integration | Queue, resume and verify downloads | Build in-app discovery, file selection and browser fallback | Test denied access, expiry, rate limits, cancellation and offline library use |
| 8. Release | Package Windows build and run restore drill | Snapshots, version rollback and manifest import | Profile export, update comparison and diagnostics | Restore on a clean test setup. Report unavailable files without silently substituting versions |

After release, prioritise read-only Vortex and MO2 migration previews, troubleshooting by disabling groups in a cloned profile, then more games. Measure import time, startup and scroll responsiveness with 2,000 synthetic mods before optimising.

## Decisions that affect data safety

- Store archive identity, installed variant and profile selection separately. Key variants by archive digest, installer choices and installer version. Pin profiles to variant IDs. Keep generated files private to the profile.
- Treat loose file priority and plugin load order separately. Later rows win loose files. Explicit per-file selections override priority. Translate ordering rules into a stable topological sort using row order for ties. Show the resulting order before saving.
- Start with copies into a disposable target. A hardlink shares writes with its source. Test same-volume hardlinks only against expendable staging copies, keeping canonical files isolated. Measure the space cost before selecting the default.
- Acquire one game lock. Recheck the preview against current state. Record ownership, previous hashes and backups before changing files. On restart, reconcile unfinished operations before allowing another deployment. Preserve unknown and externally changed files for review. Purge only verified managed files and restore originals.
- Offer compatible tools during setup. Show source, version and destination. Automate installation only where permitted. Keep manual selection available. Never run a downloaded executable during import.
- Keep tokens in OS credential storage. Store stable source IDs or public page links in exports. Exclude credentials, signed download URLs, saves, absolute paths and mod binaries.

## Reference investigations before implementation

Record the commit, relevant files, behaviour, tradeoff and licence for each investigation. Use original implementations unless reuse has been cleared.

1. [Vortex](https://github.com/Nexus-Mods/Vortex) is primary. Trace install → staging → conflict rules → deployment manifest → external change → purge. Repeat with a profile switch and failed install. Separately trace Nexus handoff and game extensions.
2. [MO2](https://github.com/ModOrganizer2/modorganizer) — compare profile persistence, file winners and priority editing against the same fixtures.
3. [Bethesda plugin](https://github.com/ModOrganizer2/modorganizer-game_bethesda) — map game directories, archive handling, save discovery and plugin state.
4. [r2modman](https://github.com/ebkr/r2modmanPlus) — study portable profile exports and missing dependencies.
5. [Nexus Mod Manager](https://github.com/Nexus-Mods/Nexus-Mod-Manager) — examine interrupted installation cleanup and original file restoration.

## Integration routine

Codex owns shared schemas, dependencies, app entry points, CI and integration. Claude 1 owns crates/storage and crates/deploy. Claude 2 owns ui/features and ui/tests. Use separate working directories for concurrent implementation once Git is available. Until then run design reviews only. Each contributor returns changed paths, tests run, failures and open decisions. Codex checks both changes together, runs the stage exit test and records the result before advancing. No pushes or publication during planning.

After each completed phase, Codex reviews the diff, commits the phase changes and pushes to `origin/main`. Verify the commit on GitHub and report the checks. Keep credentials, local proposals, build output and unrelated edits out of the commit. If the remote branch has advanced, reconcile the changes before pushing. Never force-push.

## Stage 0 decisions

The two [review reports](docs/team/reviews/run-ZseBKD) informed the [v1 demo contract](docs/team/contract.md). Stage 1 starts with typed commands and fixture data. Storage implements the profile tables and migrations. Interface builds the picker, library and ordered rows against the same fixture. Show selected and deployed profiles separately. Keep drag and keyboard changes in a draft until Save. Preserve drafts on stale revisions. Provide Move buttons, Alt+Arrow shortcuts and spoken position changes. Show file winners even for unchanged files. Defer the Plugins screen to stage 6.

## Phase 1 foundation

The sample workspace targets one game. Its local database and synthetic catalogue are separate from future real installations. The workspace command accepts the tagged actions in ui/types.ts. Rust rejects invalid profiles, stale revisions and duplicate versions of the same mod family. A saved profile and the selected profile ID change atomically. Opening a draft has no effect on any game.

### Reference notes

- [Vortex profile state](https://github.com/Nexus-Mods/Vortex/blob/50655f6e3d8233a090ede6ba645646baf055f96d/src/renderer/src/extensions/profile_management/reducers/profiles.ts) and [profile switching](https://github.com/Nexus-Mods/Vortex/blob/50655f6e3d8233a090ede6ba645646baf055f96d/src/renderer/src/extensions/profile_management/index.ts), GPL v3. Vortex tracks per-profile mod enablement and activation, with a deployment step in the switch flow. Atrium keeps profile selection separate from deployment so inspecting a different loadout leaves the game alone.
- [MO2 profiles](https://github.com/ModOrganizer2/modorganizer/blob/4ba22f0d8b6f9e08e44008b8395cd774551b4ebe/src/profile.cpp), GPL v3 or later. MO2 inverts the ordering when reading and writing modlist.txt. Atrium stores explicit positions in display order, including disabled rows. A later migration adapter should handle that inversion at import only.
- Both investigations informed behaviour. No upstream source code was copied. The deployment, game-specific and portability investigations remain in their respective phases.

### Division of work

Claude 1 supplied schema.sql, rows.rs and the row-level tests. Claude 2 supplied ProfilePicker.tsx and order.ts. Codex reviewed and integrated those files, built the rest of the desktop application, and added the cross-layer tests. Source proposals land in separate ignored folders. The launcher never executes or installs a proposal. The normal app does not require Claude accounts.

## Phase 2 local library

The app opens an empty local catalogue with a Default profile. The native picker and window drop handler issue tokens for local ZIPs. The webview supplies a token and mod metadata. Import runs on a worker thread and reports progress for the matching token. Importing never changes a profile or runs an installer.

The importer copies and hashes the ZIP in private staging, checks the directory and member limits, then streams files into objects named by SHA-256. The manifest preserves archive paths for inspection. Treat them as archive-relative until an installer determines the game-relative paths. For this phase, one ZIP digest identifies one variant. Extend that mapping for installer choices in Phase 6.

A writer lock serialises library changes. SQLite records versions, file references and bookmarks. Ordinary failures and cancellation roll back new objects and leave shared files intact. A forced process exit can still leave unreferenced objects or staging files. Plan recovery under the writer lock before deployment.

### Reference and contributors

[Vortex InstallManager](https://github.com/Nexus-Mods/Vortex/blob/50655f6e3d8233a090ede6ba645646baf055f96d/src/renderer/src/extensions/mod_management/InstallManager.ts#L1806-L1941), GPL v3, extracts to a temporary installation path and removes that path after processing. Atrium takes the same staging approach. It preserves the ZIP alongside shared file objects, which costs extra space but lets profiles reuse individual files across versions. The implementation uses original code.

Claude 1 supplied Windows path validation and its tests. Claude 2 supplied the metadata fields, file size formatting and version suggestions. Codex integrated both proposals, wrote the importer, catalogue and desktop commands, built the library flows and checked them against the Rust storage layer.

### Exit checks

The macOS checks cover duplicate ZIPs, shared files, independent pins across restarts, removal protection, cancellation during publication and verification, and rejection of unsafe paths, links, corrupt entries and excessive expansion. The packaged app imported two synthetic archives through the native picker, displayed both manifests and removed each unused version. Automated UI tests deliver drop events through the desktop adapter. Windows verification remains pending.
