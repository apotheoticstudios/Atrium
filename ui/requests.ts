import type { Collection, Comparison, Member, Used } from './collections'
import type {
  Difference,
  Event,
  FileChanges,
  GameFiles,
  OpenRun,
  Past,
  Restored,
  RunReport,
  Search,
  TextChange,
  Verified,
} from './history'
import type { IniChange, IniFile, IniSetting, Needed, Save } from './saves'
import type { Summary } from './preview'
import type { Progress, Target, Workspace } from './types'

/** A copy of the catalogue, which has no mods in it. */
export type Backup = {
  name: string
  /** In milliseconds since 1970, as all times. */
  time: number
  bytes: number
  /** Made before an update changed the catalogue, so older versions of Atrium can open it. */
  update: boolean
}

/** What another mod manager has in its folder. */
export type Found = { manager: 'mo2' | 'vortex'; mods: number; bytes: number; profiles: string[] }
/** What came over, and in words what did not. */
export type Brought = { workspace: Workspace; mods: number; notes: string[] }

/** A part of a report, which becomes a file with this name. */
export type Part = { name: string; text: string }

/** What the person writes about a mod, for all of its versions. */
export type ModDetails = { note: string; mark: string }
/** What is missing stays as it is. */
export type ModEdit = {
  modIds: string[]
  /** Only for a single mod. */
  name?: string
  author?: string
  category?: string
  mark?: string
  note?: string
}
/** A heading in the mod list of a profile. */
export type Section = {
  name: string
  mark: string
  closed: boolean
  /** The `modId` of the first mod behind it, or null if there is none. */
  before: string | null
}

/** What the command `request` answers. Each one is described in `crates/storage/src/requests.rs`. */
export type Answers = {
  libraryFolder: string
  /** The same if the user closes the dialog of the system. */
  moveLibrary: null

  /** What somebody who helps needs to know, without anything private. */
  report: Part[]
  /** Null, whether it was saved or the person closed the dialog of the system. */
  saveReport: null

  /** By `modId`, without the mods that have neither. */
  modDetails: Record<string, ModDetails>
  editMods: null
  sections: Section[]
  setSections: null
  listText: string
  /** True once the file is there, or null if the person closed the dialog of the system. */
  saveList: true | null

  /** The newest ones first. */
  events: Event[]
  event: Event
  eventFiles: FileChanges
  /** Everything that happened to one file, the newest first. */
  fileHistory: Past[]
  setNote: Event
  /** What has to change to get from one moment to the other. */
  compareProfiles: Difference
  restoreProfile: Restored

  openRuns: OpenRun[]
  runReport: RunReport
  /** A crash log as it was written. */
  runText: string
  textChange: TextChange
  /** Null as the verdict goes back to the guess of the library. */
  setVerdict: Event
  /** Updates the mod with the output of a tool, after a run that went well. */
  captureOutput: { name: string; made: 'added' | 'updated' | 'same' | 'nothing' }
  /** Makes a mod from files that a program wrote. */
  capture: { variantId: string }

  /** Reads every file again. */
  verify: Verified
  backups: Backup[]
  makeBackup: null
  /** Atrium restarts after this. */
  restoreBackup: null
  /** Asks for the folder of another manager. Null if the user closes that dialog. */
  lookAtManager: Found | null
  /** Copies the mods from the folder that `lookAtManager` looked at. */
  bringOver: Brought
  /** Every step goes to the log of Atrium until it closes. */
  detailedLog: null
  checkGameFiles: GameFiles
  /** These two change the copy of the profile, and the first one also opens it. */
  beginSearch: Search
  answerSearch: Search
  /** Those that are not over. */
  searches: Search[]
  /** All files that the profile has, with their settings. */
  iniSettings: [IniFile, IniSetting[]][]
  setIni: null
  /** Whether Skyrim only gets the saves of this profile. */
  ownSaves: boolean
  setOwnSaves: null
  neededBySave: Needed[]
  /** They go to the folder `removed`. */
  removeSaves: null
  copySaves: null

  /** Deletes the copy and opens the profile again. */
  endSearch: Workspace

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
  /** Calls back when a run changes, with its event once it is over. */
  runs: (cb: (finished: Event | null) => void) => Promise<() => void>
  /** Stops waiting for a program, which goes on by itself. */
  release: (id: number) => Promise<void>
  /** The saves of a profile, newest first. `id` is its last check. */
  saves: (id: Summary['id'], target: Target) => Promise<Save[]>
  /** For a library that does not open. */
  backups: () => Promise<Backup[]>
  /** Atrium restarts after this. */
  restore: (name: string) => Promise<void>
  /** Asks for its folder, and answers false if the user closes that dialog. */
  find: () => Promise<boolean>
}
