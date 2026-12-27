import type { Variant, Row, Policy, Target } from './types'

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
/** The other mod is overwritten by the selected one, overwrites it, or both. */
export type Relation = 'overwritten' | 'overwrites' | 'both'

export type ExplorerProps = {
  summary: Summary
  api: Pick<PreviewApi, 'files'>
  manualOrder?: Row[]
  variants: Variant[]
  onOverride: (key: string, variantId: string | null) => void
  onError: (error: unknown) => void
  comparing: boolean
}

export type Draft = { rows: Row[]; policy: Policy }
export type Report = {
  order: Row[]
  cycle: string[]
  analysis: Summary | null
  folder: string | null
  revision: number
}
export type PreviewApi = {
  inspect: (request: { target: Target; draft: Draft | null }) => Promise<Report>
  compare: (target: Target) => Promise<Report | null>
  files: (id: Summary['id'], query: FileQuery) => Promise<FilePage>
  related: (id: Summary['id'], variantId: string) => Promise<Record<string, Relation>>
}
