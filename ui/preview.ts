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
export type Blocker = { code: string; path: string; message: string }
export type Analysis = { files: PreviewFile[]; blockers: Blocker[] }
export type ExplorerProps = {
  analysis: Analysis
  manualOrder?: Row[]
  variants: Variant[]
  onOverride: (key: string, variantId: string | null) => void
  comparing: boolean
}

export type Draft = { rows: Row[]; policy: Policy }
export type Report = {
  order: Row[]
  cycle: string[]
  analysis: Analysis | null
  folder: string | null
  revision: number
}
export type PreviewApi = {
  inspect: (request: { target: Target; draft: Draft | null }) => Promise<Report>
  compare: (target: Target) => Promise<Report | null>
}
