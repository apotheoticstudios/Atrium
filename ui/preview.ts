import type { Row, Policy, Target } from './types'

export type Provider = {
  variantId: string
  path: string
  digest: string
  bytes: number
}
export type PreviewFile = {
  key: string
  path: string
  providers: Provider[]
  winnerId: string
  reason: 'single' | 'priority' | 'override'
  operation: 'add' | 'replace' | 'unchanged' | 'blocked' | null
  beforeDigest: string | null
  /** The key that this file has in most mods, if it goes elsewhere. A choice for it counts too. */
  also?: string
}
/** `file` is the key of the listed file that this is about, if there is one. */
export type Blocker = { code: string; path: string; message: string; file: string | null }

export type Filter =
  | 'all'
  | 'conflict'
  | 'identical'
  | 'single'
  | 'chosen'
  | 'changes'
  | 'add'
  | 'replace'
  | 'unchanged'
  | 'blocked'
export type Listed = Pick<PreviewFile, 'key' | 'path' | 'winnerId'>
/** The backend keeps the complete file list, which is huge for many mods, and sends pages. */
export type Summary = {
  id: number
  totals: Record<Filter, number>
  counts: Record<string, { wins: number; losses: number }>
  plugins: Listed[]
  archives: Listed[]
  blockers: Blocker[]
}
export type FileQuery = {
  text: string
  /** A file has to pass all of these. */
  filters: Filter[]
  selected: { key: string } | { index: number } | null
  /** Asks for the rows around this one instead of those around the selected file. */
  around: number | null
}
export type FilePage = {
  /** Number of files that match the query. */
  total: number
  /** Position of the first of `files` among them. */
  offset: number
  files: PreviewFile[]
  /** The selected file, even if it does not match. Without one, the first match. */
  selected: { index: number | null; file: PreviewFile } | null
}
export type Draft = { rows: Row[]; policy: Policy }
export type Report = {
  order: Row[]
  cycle: string[]
  analysis: Summary | null
  folder: string | null
  revision: number
}
export type PluginLine = Pick<Plugin, 'name' | 'enabled'>
export type Plugin = {
  name: string
  enabled: boolean
  /** The number that Skyrim loads it under, such as 05 or FE:01A. */
  index: string | null
  master: boolean
  light: boolean
  /** Skyrim always loads it, in a place of its own. */
  fixed: boolean
  masters: string[]
  /** Those of the masters that Skyrim would not find. */
  missing: string[]
  /** The mod that it comes from, unless it is only in the game folder. */
  variantId: string | null
  /** Why Skyrim cannot load it. */
  problem: string | null
  /** Its mod is disabled, so it only shows where it would be. */
  modOff: boolean
}
export type PreviewApi = {
  inspect: (request: { target: Target; draft: Draft | null }) => Promise<Report>
  /** With `archives`, it answers about the files that `archives` found. */
  files: (id: Summary['id'], query: FileQuery, archives?: boolean) => Promise<FilePage>
  /** Reads the BSA archives of a saved profile. A provider then has the name of its archive. */
  archives: (id: Summary['id'], target: Target) => Promise<Summary>
  /** The load order of a saved profile. Saves `order` first if there is one. */
  plugins: (id: Summary['id'], target: Target, order: PluginLine[] | null) => Promise<Plugin[]>
}
