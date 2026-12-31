import type { Target } from './types'

export type Level = 'blocked' | 'warning' | 'hint'
/** What a mod is made for, where there are others for the same: a body, or an edition of Skyrim. */
export type Fits =
  ('cbbe' | '3ba' | 'coco' | 'tbd' | 'bhunp' | 'unp' | 'ube' | 'himbo' | 'vanilla') | ('se' | 'ae')
/** What the note of a mod that another one lists says about it. */
export type Sign = {
  /** Not everybody needs it. */
  optional: boolean
  /** Nothing says clearly whether everybody needs it. */
  check?: boolean
  /** Only one of those with the same number is needed. */
  choice?: number | null
  fits?: Fits | null
}
/** Either a mod of the library or a page on Nexus Mods. */
export type Need = Sign & {
  modId: string | null
  nexusMod: number | null
  name: string
  note: string
}
export type Problem = {
  /** What hiding it goes by. Several problems can share one. */
  key: string
  /** Skyrim does not start with the first. */
  level: Level
  title: string
  text: string
  files: string[]
  /** The versions of mods that it is about. */
  mods: string[]
  /** What would help. */
  fix: 'enable' | 'disable' | 'reinstall' | 'run' | 'update' | null
  /** The page on Nexus Mods of a mod that would help. */
  page?: number
  /** What is missing, if it is about something that mods need. */
  need?: Need
  /** All that would do, if only one of several is needed. */
  choices?: Need[]
  silenced: boolean
}
/** What a mod needs: as the person says, and as its page on Nexus Mods does. */
export type Needs = { own: Need[]; page: Need[] }
/** Versions in the library whose page on Nexus Mods is known, or null while the library is busy. */
export type Sources = { variantId: string; modId: number }[] | null

export type ProblemsApi = {
  /**
   * Compares every file of the profile, which can take minutes the first time. Fails with
   * `CANCELLED` as soon as anything else needs the library.
   */
  list: (target: Target) => Promise<Problem[]>
  silence: (target: Target, key: string, silent: boolean) => Promise<unknown>
  /** Why a mod of the profile does what it does. Without reasons, all of it is in the game. */
  explain: (target: Target, variantId: string) => Promise<{ reasons: string[] }>
  /** By the `modId` of each mod that needs something. */
  needs: () => Promise<Record<string, Needs>>
  setNeeds: (modId: string, needs: Need[]) => Promise<unknown>
  /** Pairs of mods that do not work together, by their `modId`. */
  clashes: () => Promise<[string, string][]>
  setClash: (one: string, other: string, on: boolean) => Promise<unknown>
  sources: () => Promise<Sources>
  /** Reads on Nexus Mods what the mods of a profile need. */
  learn: (profileId: string) => Promise<Sources>
  /** The same for these pages, but nothing waits for it or shows it. */
  ask: (pages: number[]) => Promise<unknown>
  /** Ends `learn`, which keeps what it found so far. */
  stop: () => Promise<unknown>
  progress: (cb: (done: number, total: number) => void) => Promise<() => void>
  /** Tells when Skyrim or a tool has ended. */
  ended: (cb: () => void) => Promise<() => void>
}
