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
export type EventQuery = {
  /** Every kind if there is none. */
  kinds?: string[]
  profileId?: string
  search?: string
  since?: number
  until?: number
  /** Only events before this number. */
  before?: number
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
