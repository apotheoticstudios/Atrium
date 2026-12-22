# Stage 0 storage review (Claude 1)

The fixture and ordering are sound, but don't freeze contract v1 until corrections 1–4 are in. I worked from your pasted text: I have no file-reading tool this session, so I haven't opened my role file in `docs/team`. No tests were run.

## Fixture trace

| Step | `textures/stone.dds` | `meshes/oak.nif` |
|---|---|---|
| Apply A | Back up BASE, write SNOW | Add TREE, record created `meshes/` |
| Switch to B | Write OAK, original stays BASE | No write, verify hash |
| Purge | Restore BASE | Remove TREE, then `meshes/` if empty |

`notes.txt` is never touched. Existing on-disk casing is kept.

## Contract corrections for Codex, by priority

1. **Define "original"** as the content Atrium first displaced, kept until purge. Switching must never back up SNOW over BASE.
2. **Add recovery commands:** `getRecovery(gameId)` and `recover(operationId)`. Until resolved, `preview` and `apply` return `RECOVERY_REQUIRED`.
3. **Make blockers all-or-nothing.** Add `resolveExternalChange(planId, path, keep)`, which releases ownership, retains any original backup and requires a new preview.
4. **Define path identity** using the Windows rules below.
5. **Add `gameId` to `createProfile`.** `preview` cannot otherwise find its target.
6. **Add `deleteProfile`.** The demo needs it, and deployment records must survive it.
7. **Add expected and resulting hashes to each change.** Make `winner` and purge `revision` nullable.
8. **Pass `{variantId, enabled}` to `setMods`.** Otherwise disabled mods lose their position.

## SQLite keys

- `variants`: `variant_id`; unique (`archive_sha256`, `choices_hash`, `installer_version`)
- `variant_files`: (`variant_id`, `path_key`)
- `profile_mods`: (`profile_id`, `position`); unique (`profile_id`, `variant_id`); variant deletion restricted
- `managed_files`: (`game_id`, `path_key`), with owner, deployed hash and original hash or absence
- `operations`: `operation_id`; at most one unfinished per game
- `journal_steps`: (`operation_id`, `seq`), with before/after hashes, temp path, backup path and state

## Transaction boundaries

1. Take the game lock, recheck the plan, then commit the operation and all steps as `prepared`.
2. Stage payloads on the target volume, outside Data. Flush and verify them.
3. For each file, flush and verify the backup, then commit `backed_up`. Recheck the target hash, replace by rename, then commit `replaced`.
4. In one transaction, update `managed_files` and the active deployment, and mark the operation `committed`. Then delete temps.

Use `synchronous=FULL`.

## Recovery between backup and replacement

The journal says `backed_up`, but the replacement may have happened. Default to rollback:

1. Take the lock, verify the target root's identity and load the unfinished operation.
2. Hash the target:
   - **Matches before:** nothing was replaced. Mark the step undone.
   - **Matches after, or missing:** restore the before content from a verified source.
   - **Anything else:** preserve it, mark `needs_review` and stop.
3. Undo earlier `replaced` steps in reverse, with the same checks.
4. Commit `rolled_back`, leaving the active deployment unchanged. Then delete temps.

During A → B, the before content is SNOW from the canonical store, not BASE.

## Windows cases

- **Aliases:** compare case-insensitively with normalised separators. Reject traversal, absolute or drive-relative paths, colons, device names, trailing dots or spaces, 8.3-style names and reparse-point parents.
- **Locks:** retry briefly, then roll back. If rollback is also locked, remain in recovery.
- **External edits:** hash at preview and immediately before replacement. Hash the displaced file too, which catches edits made in between.

## Executable tests

1. **Round trip:** apply A, apply B, apply A, delete B, purge. Hashes, casing and directories match the initial tree.
2. **Crash injection:** kill after every durable write, including during recovery. Restart yields the complete old or new state, and repeating recovery changes nothing.
3. **External edit:** edit TREE, then preview purge. It reports a blocker, and `apply` changes nothing. Editing after preview returns `STALE_PLAN`.
4. **Hostile paths:** import each rejected alias, plus an archive containing both `stone.dds` and `STONE.dds`. Each fails without residue.
5. **Locked file (Windows):** lock `stone.dds` after `oak.nif` is written. Expect `TARGET_LOCKED`, TREE removed and BASE intact. Retry succeeds after unlocking.
