import type { Failure } from './features/failure'
import type { Sign } from './problems'

export type Account = { name: string; premium: boolean }
export type Range = [number | null, number | null]
export type Sort =
  | 'createdAt'
  | 'endorsements'
  | 'downloads'
  | 'uniqueDownloads'
  | 'updatedAt'
  | 'name'
  | 'size'
  | 'lastComment'
  | 'random'
export type NexusQuery = {
  text: string
  sort: Sort
  up: boolean
  /** Shuffles always in the same way for the same number. */
  seed: number
  offset: number
  /** Seconds since 1970. */
  since: number | null
  until: number | null
  categories: string[]
  languages: string[]
  tags: string[]
  withoutTags: string[]
  description: string
  author: string
  uploader: string
  /** Null for both kinds. */
  adult: boolean | null
  /** In KB. */
  size: Range
  downloads: Range
  endorsements: Range
  updated: boolean
  withoutMods: number[]
}
type Named = { name: string | null }
/** Nexus Mods can leave out anything but the ID. */
export type NexusMod = {
  modId: number
  name: string | null
  summary: string | null
  author: string | null
  version: string | null
  createdAt: string | null
  updatedAt: string | null
  downloads: number | null
  endorsements: number | null
  /** In KB. */
  fileSize: number | null
  pictureUrl: string | null
  thumbnailLargeUrl: string | null
  modCategory: Named | null
  tags: Named[] | null
  adultContent: boolean | null
}
export type NexusFile = {
  fileId: number
  /** The same for all versions of one file. */
  groupId: number | null
  name: string | null
  version: string | null
  /** MAIN, UPDATE, OPTIONAL, MISCELLANEOUS, OLD_VERSION, ARCHIVED or REMOVED. */
  category: string | null
  primary: number | null
  description: string | null
  /** Seconds since 1970. */
  date: number | null
  sizeInBytes: string | null
  /** Without an ending if nobody knows what kind of file it is. */
  filename: string
}
export type NexusDetails = {
  mod: NexusMod
  description: string
  needs: (Sign & {
    modId: string
    gameId: string
    modName: string | null
    notes: string | null
    /** Where it is if not on Nexus Mods. The author of the mod wrote it, so it can be anything. */
    url?: string | null
  })[]
  files: NexusFile[]
}
/** How many mods each of them has. */
export type Facets = Record<'categories' | 'tags' | 'languages', Record<string, number>>

/** A file that Atrium downloads, or a collection. */
export type Load = {
  id: string
  /** The last two have no file any more. */
  state: 'waiting' | 'running' | 'paused' | 'failed' | 'finished' | 'cancelled' | 'imported'
  done: number
  total: number | null
  error: Failure | null
  /** When it ended, in seconds since 1970. */
  at: number | null
  modId: number
  fileId: number
  /** These are empty until Nexus Mods has said what the file is. */
  filename: string
  name: string
  version: string
  author: string
  collection?: { slug: string; revision: number }
  /** Instead of a file on Nexus Mods, it is from this page of another site. */
  site?: { page: string }
  /** The window of a site downloads it, and nothing here can pause that. */
  outside?: boolean
}
/** How fast files arrive, in bytes a second. */
export type Speed = {
  /** Of all downloads together, for each of the last 300 seconds. The newest is the last. */
  seconds: number[]
  running: { id: string; done: number; total: number | null; speed: number }[]
}
/** What the last look for an update found. */
export type NewerFile = {
  fileId: number
  name: string
  version: string
  uploaded: number
  /** What the author says about it. */
  about?: string | null
}
export type Outcome =
  /** `before` has those between it and the one in the library. The newest comes first. */
  | ({ type: 'newer'; before?: NewerFile[] } & NewerFile)
  | { type: 'current' | 'withdrawn' | 'unknown' }
/** A version in the library whose page on Nexus Mods is known. */
export type Source = {
  variantId: string
  modId: number
  fileId: number | null
  /** Seconds since 1970. */
  checked: number | null
  outcome: Outcome | null
}
export type NexusAction =
  | { type: 'status' | 'stop' | 'importAll' | 'clear' | 'tracked' }
  | { type: 'setSource'; variantId: string; address: string }
  /** Looks for the page that has this exact file. */
  | { type: 'identify'; variantId: string }
  /** Null means the whole library. */
  | { type: 'checkUpdates' | 'learnNeeds'; profileId: string | null }
  /** Offers a file that is here already for import again. */
  | { type: 'download'; modId: number; fileId: number }
  /** Offers a complete download for import once more. */
  | { type: 'offer'; id: string }
  /** The page where a free account starts a download. */
  | { type: 'openPage'; modId: number; fileId: number }
  | { type: 'openLink'; link: string }
  /** To remove one that is not over cancels it, and one that is over leaves the list. */
  | { type: 'pause' | 'resume' | 'remove'; id: string }
  | { type: 'pauseAll'; on: boolean }
  /** How many downloads run at once. The others wait. */
  | { type: 'atOnce'; most: number }
  /** Null means the folder of all downloads. */
  | { type: 'openFolder'; id: string | null }
  | { type: 'handleLinks'; on: boolean }
  /** Only after a press of the user, as `track`. */
  | { type: 'endorse'; modId: number; version: string; on: boolean }
  | { type: 'track'; modId: number; on: boolean }
  /** Asks for the newest revision of a collection. */
  | { type: 'collection'; slug: string }
export type Loads = {
  downloads: Load[]
  /** Why the last link from the website did not start a download. */
  problem: Failure | null
}
export type NexusState = Loads & {
  /** Null where links of the website cannot open in Atrium. */
  handlesLinks: boolean | null
  /** How many downloads run at once. */
  atOnce: number
  /** Null while the library is busy. */
  sources: Source[] | null
  /** The IDs of the mods after `tracked`, and the newest revision after `collection`. */
  answer: unknown
}

/** The desktop makes all requests. The key goes there once and never comes back. */
export type NexusApi = {
  /** Null if nobody is signed in. */
  account: () => Promise<Account | null>
  signIn: (key: string) => Promise<Account>
  signOut: () => Promise<void>
  /** `next` is where the next page begins, and counts the mods that were left out too. */
  mods: (query: NexusQuery) => Promise<{ total: number; mods: NexusMod[]; next: number }>
  facets: (adult: boolean) => Promise<Facets>
  details: (id: number) => Promise<NexusDetails>
  /** Opens a mod, one of its files, or without an ID the page with the key, in the browser. */
  open: (id: number | null, file?: number) => Promise<void>
  act: (action: NexusAction) => Promise<NexusState>
  /** Tells whenever a download changes, apart from how far it is. */
  loads: (cb: (loads: Loads) => void) => Promise<() => void>
  /** How far the download with this ID is, or without one the look for updates or needs. */
  work: (
    cb: (work: { id: string | null; done: number; total: number }) => void,
  ) => Promise<() => void>
  speed: () => Promise<Speed>
  /** Tells the ID of a collection that was downloaded and now is in the library. */
  collected: (cb: (id: string) => void) => Promise<() => void>
}
