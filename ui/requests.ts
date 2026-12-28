import type { Collection, Comparison, Member, Used } from './collections'
import type { Difference, Event, Restored } from './history'
import type { Progress } from './types'

/** A copy of the catalogue, which has no mods in it. */
export type Backup = {
  name: string
  /** In milliseconds since 1970, as all times. */
  time: number
  bytes: number
  /** Made before an update changed the catalogue, so older versions of Atrium can open it. */
  update: boolean
}

/** A part of a report, which becomes a file with this name. */
export type Part = { name: string; text: string }

/** What the command `request` answers. Each one is described in `crates/storage/src/requests.rs`. */
export type Answers = {
  libraryFolder: string
  /** The same if the user closes the dialog of the system. */
  moveLibrary: null

  /** What somebody who helps needs to know, without anything private. */
  report: Part[]
  /** Null, whether it was saved or the person closed the dialog of the system. */
  saveReport: null

  /** The newest ones first. */
  events: Event[]
  setNote: Event
  /** What has to change to get from one moment to the other. */
  compareProfiles: Difference
  restoreProfile: Restored

  /** The newest one first. */
  collections: Collection[]
  collection: Member[]
  /** Installs a mod of a collection whose archive is there already. */
  installCollected: { variantId: string; notes: string[] }
  /** Lets a version in the library stand for a mod of a collection. */
  setCollected: null
  useCollection: Used
  compareCollections: Comparison
  /** Its mods stay in the library and in the profiles. */
  removeCollection: null
}
export type Ask = <K extends keyof Answers>(
  type: K,
  more?: Record<string, unknown>,
) => Promise<Answers[K]>

export type Desk = {
  ask: Ask
  /** How far the one request is that takes long. */
  progress: (cb: (progress: Progress) => void) => Promise<() => void>
  cancel: () => Promise<void>
  /** For a library that does not open. */
  backups: () => Promise<Backup[]>
  /** Atrium restarts after this. */
  restore: (name: string) => Promise<void>
  /** Asks for its folder, and answers false if the user closes that dialog. */
  find: () => Promise<boolean>
}
