import type { Offer, Progress } from './types'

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
  needs: { modId: string; gameId: string; modName: string | null; notes: string | null }[]
  files: NexusFile[]
}
/** How many mods each of them has. */
export type Facets = Record<'categories' | 'tags' | 'languages', Record<string, number>>

/** The desktop makes all requests. The key goes there once and never comes back. */
export type NexusApi = {
  /** Null if nobody is signed in. */
  account: () => Promise<Account | null>
  signIn: (key: string) => Promise<Account>
  signOut: () => Promise<void>
  mods: (query: NexusQuery) => Promise<{ total: number; mods: NexusMod[] }>
  facets: (adult: boolean) => Promise<Facets>
  details: (id: number) => Promise<NexusDetails>
  /** Opens a mod, one of its files, or without an ID the page with the key, in the browser. */
  open: (id: number | null, file?: number) => Promise<void>
  get: (id: number, file: number) => Promise<Offer[]>
  cancel: () => Promise<void>
  progress: (cb: (progress: Progress) => void) => Promise<() => void>
}
