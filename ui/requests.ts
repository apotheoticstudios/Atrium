import type { Collection, Install, Member } from './collections'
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
import type { ModSettings, SettingsMod, Theirs } from './modsettings'
import type { OutfitAnswers, Outfits } from './outfits'
import type { Clothing, ClothingModel, ClothingPicture } from './clothing'
import type { Looks, LooksPlayed, Sex, Shown, TattooPicture } from './looks'
import type { Card } from './people'
import type { IniChange, IniFile, IniSetting, Needed, Save } from './saves'
import type { Summary } from './preview'
import type { Fits } from './problems'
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

/** What one step of an update did. */
export type Updated = {
  /** What was made again, such as `clothes`. The profile has it, but the game does not yet. */
  made: string | null
  /** How many outfits only BodySlide can build. After `'yes'`, nothing is kept yet then. */
  left: number
  /** The mods whose clothes people wear for the first time, or no mod if nobody gets any now. */
  news: { mods: string[]; people: number } | null
  /** How many outfits could not be built. */
  lost: number
  /** What did not work. It is `off` if Skyrim would not start with the last one. */
  failed: { makes: string; message: string; off: boolean } | null
}

/** A file that somebody changed in the folder of a mod. */
export type Edited = { variantId: string; path: string }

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

/** What Atrium knows about the version of Skyrim and about changing it. */
export type VersionState = {
  /** Such as 1.6.1170. */
  version: string | null
  /** The versions whose files Steam can download, the newest first. */
  choices: string[]
  /** Why Atrium cannot change it. */
  refusal: string | null
  /** Steam runs right now. */
  steam: boolean
  /** What Steam does with this copy, in bytes. Null if it does not know this one. */
  update: { idle: boolean; done: number; total: number } | null
  /** The files that the last change replaced. */
  kept: {
    from: string
    bytes: number
    /** They still make the old version again. */
    fits: boolean
    /** Files of the game that something else changed since. No more than 20 of them. */
    changed: string[]
  } | null
  /** The version that a change did not get to. */
  stopped: string | null
}
/** The mods of a profile that do not go with a version, as version IDs. */
export type VersionFit = {
  mods: string[]
  /** Those that would work if Address Library had its file for this version. */
  unaided: string[]
}
/** A tool in the library that gets a folder of its own, such as SSEEdit. */
export type Program = {
  /** Its version in the library. */
  id: string
  kind: 'xedit' | 'dyndolod'
  name: string
  version: string
  /** Where it goes, or null if the person has to choose. */
  folder: string | null
  /** The version that is set up now. */
  from: string | null
}
export type Lack = 'visual' | 'dotnet' | 'resources' | 'dll' | 'texgen' | 'deploy'
export type Programs = {
  offers: Program[]
  /** What each tool lacks, by its ID. The most important one comes first. */
  lacks: Record<string, Lack[]>
  /** The output that has to be off while a tool runs again, by the ID of the tool. */
  old: Record<string, string>
}
export type VersionDownload = {
  /** One line for the console of Steam each. */
  parts: { command: string; state: 'waiting' | 'downloading' | 'done' }[]
  /** Steam runs right now. */
  steam: boolean
  /** The size of the whole version, if it is known. */
  bytes: number | null
  /** How many bytes the replaced files take afterwards, at most. */
  keeps: number
  /** How many bytes the change needs on that drive besides, at most. */
  needs: number
}

/** The files about what the person solved. */
export type Solved = { on: boolean; files: number }
/** Where Atrium sends them. */
export type Inbox = { repository: string | null; problem: string | null }
export type InboxAction =
  | { type: 'status' | 'disconnect' | 'send' | 'newToken' }
  | { type: 'connect'; repository: string; token: string }

/** What a program beside Atrium made, as a mod of the profile. */
export type MadeMod = {
  name: string
  made: 'added' | 'updated' | 'same' | 'nothing'
  id: string | null
}
/** What the command `request` answers. Each one is described in `crates/storage/src/requests.rs`. */
export type Answers = {
  libraryFolder: string
  /** Opens the folder of a profile. */
  profileFolder: string
  /** The same for a version of a mod. */
  modFolder: string
  /** Answers with those that still need a decision. */
  settleEdited: Edited[]
  /** The same if the user closes the dialog of the system. */
  moveLibrary: null

  /** What somebody who helps needs to know, without anything private. */
  report: Part[]
  /** Null, whether it was saved or the person closed the dialog of the system. */
  saveReport: null

  /** By `modId`, without the mods that have neither. */
  modDetails: Record<string, ModDetails>
  /** The bodies in the library, by their versions. */
  bodies: Record<string, Fits>
  editMods: null
  sections: Section[]
  setSections: null
  listText: string
  /** True once the file is there, or null if the person closed the dialog of the system. */
  saveList: true | null

  /** The newest ones first. */
  events: Event[]
  eventFiles: FileChanges
  /** Notes what changed while nothing ran that Atrium started. Null if nothing did. */
  lookOutside: Event | null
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
  /** Whether SSE Display Tweaks has a size of its own, which can win over that of Atrium. */
  tweaksSize: boolean
  modSettings: ModSettings
  /** Only what the profile has of its own, not what all of them share. */
  otherSettings: Theirs[]
  /** Goes back to the default of the mod if there is no value. Says for each why it was refused. */
  setModSettings: (string | null)[]
  setInSaves: null
  saveModSettings: SettingsMod
  outfits: Outfits
  /** The outfit with this `mesh` in 3D, as the next build makes it. */
  outfitModel: ClothingModel
  /** One for each of `shapes`, in the same order. With `turns` they have a model, and else a picture. */
  outfitFigures: Shown[]
  /** What a thing with this mesh is called in the game. The paths are in small letters. */
  outfitNames: Record<string, string>
  /** Builds what has changed and then says the same as `outfits`. With `bodySlide` the desktop asks
   * first whether that may start for the rest, and nothing comes back after a no. */
  buildOutfits: Outfits | null
  /** Makes a mod of what was built. If nothing was, its last version is still in the profile. */
  keepOutfits: MadeMod
  /** Says what was chosen for the build before the last one, and puts it back. If only the choices
   * are left of it, nothing changes, and it has to be built again. */
  lastOutfits: { answers: OutfitAnswers; build: boolean }
  clothing: Clothing
  /** One for each of `things`, in the same order. */
  clothingPictures: ClothingPicture[]
  /** One of these things in 3D, or why there is nothing to show. */
  clothingModel: ClothingModel
  /** None if Spell Perk Item Distributor was never in a game. `people` are those with new clothes. */
  clothingPlayed: LooksPlayed | null
  /** Makes a mod of the rules. If nobody gets anything, its last version is still in the profile. */
  keepClothing: MadeMod
  looks: Looks
  /** One for each of `textures`, in the same order. */
  tattooPictures: TattooPicture[]
  /** One for each of `shapes`, in the same order. With `turns` they have a model, and else a picture. */
  shapeFigures: Shown[]
  /** None if the part for the game was never in one. */
  looksPlayed: LooksPlayed | null
  /** Of the own character in the newest save. Nothing without one. */
  ownSex: Sex | null
  /** Makes a mod of the rules. If nobody gets anything, its last version is still in the profile. */
  keepLooks: MadeMod
  /** Why somebody wears what they wear and looks as they do. */
  person: Card
  /** Makes one result of the three above again that is out of date, or none if there is none. The
   * profile has to be deployed. For `outfits: 'bodySlide'` the desktop asks as for `buildOutfits`. */
  update: Updated | null
  /** These NPCs stay as they are, whatever the rules for clothes and looks say. */
  neverChange: null
  /** The rules are also about those who can follow the player. */
  followersToo: null
  /** What somebody is, for the clothes and the looks. */
  tagPeople: null
  /** All of these at once, to take changes back. */
  setPeople: null
  /** Whether Skyrim only gets the saves of this profile. */
  ownSaves: boolean
  setOwnSaves: null
  neededBySave: Needed[]
  /** They go to the folder `removed`. */
  removeSaves: null
  copySaves: null

  gameVersion: VersionState
  checkVersion: VersionFit
  versionDownload: VersionDownload
  /** Has Steam download what is not there yet. Takes some seconds. */
  downloadVersion: null
  /** These two change files of the game. */
  changeVersion: null
  changeBack: null
  deleteOldVersion: null
  /** Has Steam update the game, and opens it. */
  updateVersion: string
  /** Opens Steam, or closes it. */
  openSteam: string

  programs: Programs
  /** Null if the person closed the dialog of the system. */
  setUpProgram: { name: string; folder: string; left: string[] } | null
  toolFolders: { kind: Program['kind']; folders: string[]; files: string[] } | null
  deleteToolFolders: null
  /** Opens a page of Microsoft in the browser. */
  runtimePage: string

  /** Deletes the copy and opens the profile again. */
  endSearch: Workspace

  solved: Solved
  collectSolved: Solved
  /** Opens the folder with these files. */
  solvedFolder: string
  /** Has to know before a button on the page Problems does something. */
  helped: null

  /** The newest one first. */
  collections: Collection[]
  collection: Member[]
  /** What the person wants of them. The newest one first. */
  collectionInstalls: Install[]
  /** Lets a version in the library stand for a mod of a collection. */
  setCollected: null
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
  /** Calls back again and again while files in the folders of the mods are not the original ones. */
  edited: (cb: (files: Edited[]) => void) => Promise<() => void>
  inbox: (action: InboxAction) => Promise<Inbox>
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
