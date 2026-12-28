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
  /** How many of its mods it works without. */
  optional: number
  installed: number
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
export type Used = { workspace: Workspace; notes: Remark[] }
export type Place = { type: 'new'; name: string } | { type: 'profile'; target: Target }
/** What differs between two revisions. */
export type Comparison = {
  mods: {
    name: string
    /** Its position in each revision, if that one has it. */
    old: number | null
    new: number | null
    oldVersion: string | null
    newVersion: string | null
    file: boolean
    choices: boolean
    rules: boolean
    optional: boolean
  }[]
  loadOrder: boolean
  pluginRules: boolean
}
/** What the person says about their own collection. */
export type About = {
  name: string
  author: string
  description: string
  installInstructions: string
  /** The versions whose files the collection has. */
  bundled: string[]
}

/** The parts that need a chosen file. `Desk` answers everything else. */
export type CollectionsApi = {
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
