# Atrium v1 contract for the offline demo

Reviewed against [storage](reviews/run-ZseBKD/storage.md) and [interface](reviews/run-ZseBKD/interface.md). Scope is a disposable target. Use opaque IDs. File paths are relative to Data. The backend validates targets and resolves paths.

## Library and profiles

- registerTarget(gameId, directoryHandle) binds one disposable root to a game. Store its filesystem identity and display label. Reject rebinding during deployment or recovery.
- listLibrary(gameId), listProfiles(gameId) and getProfile(profileId) return display names and IDs. Variants include size and file count. Profiles include gameId, revision and ordered rows.
- importArchive(gameId, fileHandle, choices) issues an operationId. Watch progress by ID. cancelImport(operationId) before publication discards staging. Completion reports archiveId, variantId and alreadyImported. Import never enables mods.
- createProfile(gameId, name, cloneFrom?) copies settings and rows by value for the same game. Share immutable variant references. Return profileId and revision.
- setMods(profileId, expectedRevision, rows) persists ordered {variantId, enabled} rows including disabled entries. Reject duplicates and stale revisions. Return the new revision. renameProfile and deleteProfile also require expectedRevision. Reject deletion of a deployed or recovering profile. Removing a profile never deletes library files or backups.
- getWinners(profileId, draftRows?) returns all file providers, display spellings, winner and reasonCode even when no changes are pending. Later enabled rows win in this demo. Plugin order is independent.

## Preview, apply and purge

getDeploymentState(gameId) returns target label, active profile and deployed revision, deployment ID and known external changes. Selecting a profile never deploys it.

preview(profileId) uses saved rows. previewPurge(gameId) targets no profile. Both return planId, kind, target label, current and next profile, nullable revision, ordered changes and blockers. No deployment means empty purge. Each change has display path, operation (add, replace, restore, remove), before and after sources (variant, original, absent), expected and resulting SHA-256 or absence, and reasonCode. Omit unchanged bytes from the write list but verify their hashes and update ownership on commit.

Blockers contain code, path, expected and actual state, message and allowed actions. Any blocker disables the whole apply. resolveExternalChange(planId, path, "keep") verifies the observed edit again, preserves the file and any original backup, releases ownership and invalidates the plan. Require a fresh preview. Exclude released paths from purge and require explicit resolution before managing them again.

apply(planId) locks the game and rechecks target identity, deployment, revision, payloads and affected paths before writing. Reject stale plans. Return operationId and resulting deployment ID or null after purge. Errors report code, affected paths, message, filesChanged and recovery actions. Never imply nothing changed if rollback is incomplete.

## Persistence and recovery

Follow the storage review's SQLite keys and transaction boundaries. Keep the first displaced original or absence until purge. Separately retain the pre-operation bytes for rollback. Switching A to B keeps BASE for purge and SNOW for rollback. Track directories created by Atrium and remove only those still empty.

Use one unfinished operation per game, durable journal steps, verified backups and staged same-volume replacements. Recheck hashes before replacement and verify displaced bytes. Commit ownership, deployment and operation completion together. Retry locks briefly before rollback.

getRecovery(gameId) reports unfinished steps. Block preview and apply with RECOVERY_REQUIRED until recover(operationId) completes. Under lock verify root identity and undo in reverse. Skip matching before states. Restore a verified before state only for matching after states. Treat unexplained absence or unknown content as needs_review. Preserve edits. Recovery must tolerate another interruption.

Compare Windows paths case-insensitively with normalised separators. Keep existing spelling. Reject duplicate aliases within one variant, traversal, absolute or drive-relative paths, colons, reserved devices, trailing dots or spaces, short-name aliases and reparse-point parents.

## Acceptance

Original textures/stone.dds contains BASE. Oak supplies textures/stone.dds with OAK and meshes/oak.nif with TREE. Snow supplies Textures/STONE.dds with SNOW. A uses [Oak, Snow], B uses [Snow, Oak]. One texture conflict. A wins SNOW, B wins OAK. A → B → A changes only the texture on each switch. Delete B, then purge. Restore BASE, remove TREE and leave notes.txt untouched. Editing TREE externally blocks purge until resolved.

Run `node --test docs/team/fixture.test.mjs` for the in-memory examples. Both reviews' acceptance lists remain required for integration. Include restart, locked-file, crash-injection and keyboard tests. The reference model cannot validate Windows filesystem behaviour.
