import type { Failure } from './features/failure'
import type { Target, Workspace } from './types'

export type Collection = {
  id: string
  /** Its name in addresses of Nexus Mods and its number there, if it comes from there. */
  slug: string | null
  revision: number | null
  info: {
    name: string
    author: string
    description: string
    installInstructions: string
    gameVersions: string[]
  }
  mods: number
  /** How many of its mods the person wants, and how many of those are installed. */
  wanted: number
  installed: number
  /** Whether it brings rules for LOOT. */
  pluginRules: boolean
  /** The IDs of the profiles that have it. */
  profiles: string[]
}
/** A mod of a collection. Its position in the list names it. */
export type Member = {
  name: string
  version: string
  author: string
  category: string
  optional: boolean
  /** Whether the person wants it. */
  wanted: boolean
  instructions: string
  origin:
    | { type: 'nexus'; modId: number; fileId: number; address: string }
    | { type: 'page'; address: string }
    | { type: 'unknown' | 'bundled' }
  filename: string | null
  bytes: number | null
  /** Mods with a lower number go first. */
  phase: number
  /** `ready` ones do not have to be downloaded. */
  state: 'installed' | 'ready' | 'missing'
  /** The version that stands for it, and one for the files that the collection changes in it. */
  versions: string[]
}
/** Something to know, and the mods or files that it is about. */
export type Remark = { message: string; names: string[] }
/** What the person says about their own collection. */
export type About = {
  name: string
  author: string
  description: string
  installInstructions: string
  /** The versions whose files the collection has. */
  bundled: string[]
}

/** A mod to leave out: its position, or what Nexus Mods says about it. */
export type Left = number | { file: number | null; name: string }
/** What the person chose in the dialog. */
export type Plan = {
  /** Its ID, if the library has it already. */
  collection: string | null
  slug: string | null
  revision: number | null
  name: string
  /** Without a profile, it goes into those that have it or another revision of it. */
  profile: string | null
  newProfile: string | null
  without: Left[]
}
/** A plan as the library keeps it. */
export type Install = Pick<Plan, 'collection' | 'slug' | 'revision' | 'name'> & {
  id: number
  /** Whether its profiles have everything that is installed. */
  over: boolean
  notes: Remark[]
}
export type RunAction =
  | { type: 'status' }
  | { type: 'start'; plan: Plan }
  /** Without a position, it tries everything again that failed. */
  | { type: 'continue'; id: number; position: number | null }
  | { type: 'pause' | 'cancel'; id: number }
  | { type: 'choose'; id: number; position: number; wanted: boolean }
/** How far an installation is. After a restart, there is none until it goes on. */
export type RunState = {
  /** The number of its plan. */
  id: number
  /** `settled` waits for `finish`. */
  mode: 'running' | 'paused' | 'settled' | 'over'
  /** Positions of mods. */
  done: number[]
  busy: number[]
  errors: [number, string][]
  /** Why it stopped by itself. */
  problem: Failure | null
}

export type SetSort = 'endorsements' | 'downloads' | 'rating' | 'updatedAt' | 'createdAt'
export type SetQuery = {
  text: string
  sort: SetSort
  up: boolean
  offset: number
  categories: string[]
  /** A version of Skyrim, or empty for all. */
  version: string
  /** Null for both kinds. */
  adult: boolean | null
}
/** A collection on Nexus Mods. */
export type NexusSet = {
  slug: string
  name: string
  summary: string
  author: string
  category: string | null
  downloads: number
  endorsements: number
  /** How many percent of the ratings are good. */
  rating: number | null
  ratings: number
  updatedAt: string | null
  createdAt: string | null
  thumbnail: string | null
  picture: string | null
  adult: boolean
  /** Null if there is nothing to install. */
  revision: number | null
  mods: number
  bytes: number
  /** The versions of Skyrim that it is made for. */
  versions: string[]
}
export type SetMod = {
  name: string
  version: string
  optional: boolean
  /** Null for one from another site. */
  modId: number | null
  fileId: number | null
}
export type SetDetails = {
  set: NexusSet
  /** Both can have Markdown. */
  description: string
  instructions: string
  mods: SetMod[]
}
/** How many collections each of them has. */
export type SetFacets = Record<'categories' | 'versions', Record<string, number>>

/** What `Desk` does not answer. */
export type CollectionsApi = {
  search: (query: SetQuery) => Promise<{ total: number; sets: NexusSet[] }>
  facets: (adult: boolean) => Promise<SetFacets>
  /** Null is the newest revision. */
  details: (slug: string, revision: number | null) => Promise<SetDetails>
  /** Opens the page of a collection, or of a mod of one in the library, in the browser. */
  open: (
    page: { type: 'collection'; slug: string } | { type: 'mod'; id: string; position: number },
  ) => Promise<void>
  run: (action: RunAction) => Promise<RunState[]>
  /** Tells whenever an installation goes on. */
  runs: (cb: (runs: RunState[]) => void) => Promise<() => void>
  /** Puts what is installed into the profiles of a plan. */
  finish: (id: number) => Promise<Workspace>
  /** Fails with NOT_COLLECTION if the file is an ordinary mod. */
  add: (token: number) => Promise<{ id: string; notes: string[] }>
  install: (
    id: string,
    position: number,
    token: number,
  ) => Promise<{ variantId: string; notes: string[] }>
  /** Null if the person closes the dialog of the system. */
  save: (target: Target, about: About) => Promise<Remark[] | null>
}
