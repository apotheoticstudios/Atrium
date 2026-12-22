**Verdict: don't freeze v1 yet.** The fixture's expected winners are consistent, but this API can't delete B, show winners for unchanged files or clear a purge blocker.

## Walkthrough
1. **Import** Oak and Snow. Both appear in the library, and profiles stay unchanged.
2. **Create A** as [Oak, Snow]. Snow wins `stone.dds`. Preview: replace `stone.dds`, add `oak.nif`.
3. **Clone to B** and move Snow above Oak. Oak now wins. Moving up *lowers* priority, so label the list ends "Top: loses conflicts" and "Bottom: wins conflicts".
4. **Switch** to B, then back to A. Each preview shows one replace, and `oak.nif` is unchanged.
5. **Purge.** Restore BASE, remove TREE. `notes.txt` is never listed.

## Layout
- **Left:** profiles, with separate "Selected" and "Deployed" labels.
- **Centre:** mods with checkbox, position, conflict count and Move up/down buttons.
- **Right:** every file in the selected mod, with winner, losers and reason in text, not colour alone.
- **Footer:** target, deployed profile, unsaved order and Preview.
- **Preview:** blockers first, then changes grouped by operation. Blockers disable Apply.

Reordering stays a draft until Save or Discard.

**Keyboard:** arrows select rows, Space toggles, Alt+Up/Down reorders, and Escape cancels a drag. Focus follows the moved row, and a live region announces its position. After saving, it announces changed winners. The drop zone also has a Choose file button.

**Empty states**
- No profiles: "Create a profile"
- No mods: "Import an archive"
- No conflicts: "No files overlap"
- No changes: "Target already matches this profile"
- No deployment: "Nothing to purge"

**Recovery messages**
- **External edit:** "`meshes/oak.nif` changed outside Atrium. Nothing was purged." Actions: Keep my edit, Cancel.
- **Stale plan:** "Files or settings changed since this preview. Nothing was applied." Action: Preview again.
- **Interrupted:** "The last deployment stopped partway. Recover before making changes." Action: Review recovery.

## File priority and plugin order
Use separate screens and never one shared list. **File priority** picks one winner per path. **Plugin order** controls how active plugins load, with later plugins overriding conflicting records. Reordering one must not silently reorder the other. Omit the Plugins screen until stage 6.

## Contract changes for Codex
1. Add `deleteProfile(profileId, expectedRevision)`. Reject deletion of the deployed profile.
2. `setMods` should take ordered `{variantId, enabled}` entries, otherwise disabled mods lose their position.
3. Add reads for profiles, library variants (including display names), deployment and recovery state.
4. Add `getWinners(profileId)`. Preview lists only changes, so winners vanish once deployed.
5. Changes need `before` and `after` sources (variant, original or none), a display path and a reason code. `winner` is undefined for restore and remove.
6. Plans need kind, target label, and current and next profile.
7. Blockers need code, path, expected and actual state, and allowed actions. Add a "keep edit" action that releases ownership. I recommend that any blocker stops the whole plan.
8. Errors need affected paths, `filesChanged` and machine-readable actions.
9. Define target selection, plus `gameId` on profiles.
10. Reserve an operation ID, progress events and cancellation for import.

## Acceptance tests
1. Using only the keyboard, clone A, reorder B and save. B shows Oak winning; A still shows Snow.
2. Disable Oak, restart, then re-enable it. Its position is unchanged.
3. Deploy A, switch to B, switch back, delete B, then purge. Previews match the walkthrough, original hashes match, and `notes.txt` survives.
4. Edit TREE, then purge. Apply is disabled, the path is named and no files change. "Keep my edit" allows a new preview that restores BASE and preserves the edit.
5. Preview B, then change its order elsewhere. Apply rejects the stale plan, changes nothing, and moves focus to the error and Preview again.

**Not checked:** I had no file-reading tool, so I reviewed your pasted text, not the files on disk or my role file in `docs/team`. No tests were run.
**Main risk:** freezing without items 1, 2, 4 and 7 would force a contract break during the first demo.
