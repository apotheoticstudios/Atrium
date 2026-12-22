# Stage 0 review from Claude 2 (interface)

I couldn't open `DEVELOPMENT.md` or `docs/team/contract.md` because this session only has image-editing tools. This review uses the plan and draft contract you pasted. I didn't change any files.

## Layout
- **Top bar:** game, a profile picker, and a deployment badge. The badge reads "Not deployed", "Deployed: A" or "External changes found".
- **Left:** the library, with a drop zone, an "Import…" button and import progress with a Cancel button.
- **Centre:** the mod list for the profile. Each row shows its priority number, a checkbox, the name and a wins/loses count.
- **Right:** tabs for **Files**, **Plugins** and **Preview**.

## Fixture walkthrough
1. **Import Oak and Snow.** A notice says "Imported 2 archives. No profiles changed."
2. **Create A and add both mods.** Clone A as B. The clone dialog says "Copies mod list and settings."
3. **Reorder B.** Move Snow above Oak by dragging, or with the keyboard. A screen-reader message says "Oak moved to position 2 of 2. Oak now wins textures/stone.dds."
4. **Files tab.** One row: `textures/stone.dds (also Textures/STONE.dds)`. Winner: Oak. Overrides: Snow. Reason: "Oak is lower in the list. Lower rows win."
5. **Preview.** Blockers appear first, then changes grouped as Add, Replace, Restore and Remove, each with a count. The target directory is shown. When Apply is disabled, the reason is shown next to it.
6. **Switch from A to B.** The preview compares the current deployment with B, so it shows one replace (SNOW→OAK).
7. **Purge.** The preview shows: restore stone.dds to BASE, remove oak.nif, and `notes.txt` is never listed. If TREE was edited, the blocker reads: "meshes/oak.nif changed outside Atrium. Your edit was kept. Purge is blocked until you decide." The actions are "Keep the file and stop managing it" or "Cancel".

## Keyboard
| Key | Action |
|---|---|
| Ctrl+O | Import |
| Ctrl+P | Switch profile |
| Ctrl+Shift+N | Clone profile |
| Alt+↑/↓ | Move a row |
| Alt+Home/End | Move a row to the top or bottom |
| Space | Enable or disable |
| F5 | Preview |
| Ctrl+Enter | Apply |
| Esc | Cancel |

Focus stays on a row after it moves. Changes are always reviewed in the preview before applying, so there's no undo shortcut.

## Loose file priority vs plugin order
- Use separate tabs and separate words. The mod list column is **"Priority"**, the plugin list is **"Load order"**, and neither name is used for the other.
- Rows can't be dragged between the two lists.
- The Plugins tab in this demo shows: "No plugins. Load order only applies to .esp/.esm/.esl files."

## Empty states
- **No archives:** "Drop archives here or press Ctrl+O."
- **No profiles:** a "Create profile" button.
- **Empty profile:** "Add mods from the library."
- **No conflicts:** "Every file has one source."
- **Nothing deployed (purge):** "Nothing deployed. Purge has nothing to do."
- **Stale edit:** "This profile changed elsewhere. Reload. Your order was not saved." Keep the unsaved order so the user can try again.

## Missing API fields (contract changes for Codex)
1. **No read commands.** Add `listProfiles`, `getProfile` (name, revision, rows) and `listLibrary` (display name, variantId, file count, size).
2. **`setMods` loses disabled mods' positions.** It only takes enabled IDs. It should take an ordered list of `{variantId, enabled}`.
3. **No live winners while editing.** Add `previewOrder(profileId, rows)` as a dry run, or return conflicts from `setMods`.
4. **`Change` fields.** Add:
   - `sourcePaths` per variant, to show case variants
   - `winnerName`
   - `reasonCode` plus parameters, instead of prose only
5. **Blockers need structure:** `{code, path, message, suggestedAction, actions[]}`.
6. **Add `getDeploymentState(gameId)`.** Return the active profile, revision and an external-change flag.
7. **Import feedback.** `importArchive` needs progress events, a cancel token and an `alreadyImported` flag.
8. **Separate error codes for stale state:** `STALE_PROFILE`, `STALE_TARGET`, `DEPLOYMENT_ACTIVE`.
9. **Missing profile commands:** `deleteProfile` and `renameProfile`. The plan's "deleting B leaves A usable" step can't happen without them.
10. **Plan expiry or invalidation signal.**

## Acceptance tests
1. **Keyboard only.** Import both mods, create A, clone it to B and reorder B with Alt+↓, without using a mouse.
   - The Files tab for B shows Oak winning with the reason; A still shows Snow.
   - The screen-reader announcement is checked.
2. **Case collision.** Exactly one conflict row appears, and it lists both spellings.
3. **Stale edit.** Bump the revision outside the UI, then reorder. The error is shown and the order the user entered is still on screen.
4. **Purge after an external edit.** The blocker is shown and Apply is disabled. After cancelling, the edited TREE file is unchanged on disk and `notes.txt` never appears in the preview.
5. **Delete B while A is deployed.** A's list, Files tab and preview are unchanged, and purge still restores BASE.

---
I couldn't check any of this against the actual repository files because I had no way to read them. Items 2, 3 and 9 under missing API fields block stage 1 UI work if they aren't resolved.
