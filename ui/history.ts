import type { Workspace } from './types'

export type Event = {
  id: number
  kind: string
  /** The mod, profile or program that it was about. */
  subject: string
  profileId: string | null
  revision: number | null
  started: number
  ended: number | null
  /** Null while it runs. */
  outcome: 'done' | 'failed' | 'cancelled' | 'undone' | 'stopped' | null
  failure: string | null
  /** What the person wrote about it. Such an event stays forever. */
  note: string | null
  details: Record<string, unknown>
  /** How many files it changed. */
  files: number
}
/** What happened to one file. */
export type FileChange = {
  path: string
  kind: 'added' | 'changed' | 'removed' | 'moved'
  /** The digest, or null if there was no file or nobody read it. */
  before: string | null
  after: string | null
  bytes: number | null
  written: number | null
  /** The mod that the file belongs to. */
  source: string | null
  /** Where a moved file was. */
  from: string | null
}
export type FileChanges = { files: FileChange[]; total: number }
/** A change of a file, and the event that made it. */
export type Past = { change: FileChange; event: Event }

/** How a run went. The library guesses, and the person can say otherwise. */
export type Verdict = 'good' | 'crashed' | 'hung' | 'notStarted' | 'failed' | 'unclear'
/** A program that Atrium started and that did not end yet. */
export type OpenRun = {
  /** The number of its event. */
  id: number
  game: boolean
  subject: string
  /** It does not respond. */
  hung: boolean
  processes: { ended: number | null }[]
  /** The next deploy waits for its output, once it has ended. */
  awaited: boolean
}
export type Cause = {
  certainty: 'proved' | 'strong' | 'hint'
  text: string
  file: string | null
  /** The mod that the file comes from. */
  source: string | null
  key: string | null
  /** New or different since the last run that went well. */
  changed: boolean
  /** The last run that went well had this too. */
  old: boolean
}
/** Something that a file says about a run. */
export type Finding = {
  kind: 'crash' | 'freeze' | 'skse' | 'log' | 'windows'
  file: string
  key: string | null
  /** These are there for a log. */
  data: { text?: string; sample?: string; level?: string; count?: number; source?: string | null }
}
export type RunReport = {
  event: Event
  /** The most certain ones first. */
  causes: Cause[]
  findings: Finding[]
  /** Earlier runs that crashed in the same place. */
  same: Event[]
  lastGood: Event | null
  /** How the profile changed since then, and what else happened. */
  since: Difference | null
  between: Event[]
}
export type TextChange = {
  settings: { section: string; key: string; before: string | null; after: string | null }[]
  /** Only those that are gone or new, with their number in the text that has them. */
  lines: { before: number | null; after: number | null; text: string }[]
}
/** A search for the mod that causes a problem. */
export type Search = {
  /** The profile that has the problem. */
  profile: string
  /** The copy of it to deploy and start. */
  trial: string
  /** Versions of mods. */
  suspects: string[]
  /** Those that are on in this trial. */
  on: string[]
  trials: number
  /** How many more starts it takes at least. */
  left: number
  done: boolean
}
/** A file that is not what it was. */
export type Damage = {
  place: 'blobs' | 'archives' | 'backups' | 'game'
  name: string
  missing: boolean
  /** The versions of mods that need it. */
  mods: string[]
}
export type Verified = { files: number; bytes: number; damaged: Damage[] }
/** What Steam's list says about the folder of Skyrim. */
export type GameFiles = { missing: string[]; changed: string[]; same: number }
export type EventQuery = {
  /** Every kind if there is none. */
  kinds?: string[]
  profileId?: string
  search?: string
  since?: number
  until?: number
  /** At most 1,000. */
  limit: number
}
/** A profile right after an event, or as it is now. */
export type Moment = { profileId: string; event: number | null }
export type Changes = {
  added: string[]
  removed: string[]
  on: string[]
  off: string[]
  moved: string[]
}
export type Difference = {
  mods: Changes
  updated: { name: string; from: string; to: string }[]
  /** The first mod of a rule loads before the second. */
  rulesAdded: [string, string][]
  rulesRemoved: [string, string][]
  winners: { path: string; from: string | null; to: string | null }[]
  /** A mod and a path. */
  hidden: [string, string][]
  shown: [string, string][]
  plugins: Changes
}
export type Restored = {
  workspace: Workspace
  /** What the profile had then and the library no longer has. */
  missing: string[]
}
