import type { Progress, Target } from './types'

export type ProfileRef = Target & { name: string }
export type Recovery = {
  id: string
  paths: string[]
  /** It was a purge, not a deploy. */
  purge: boolean
  /** Recovery was tried, and `paths` are only the files that it could not restore. */
  review: boolean
}
export type DeploymentState = {
  folder: string | null
  /** The folder is the one of Skyrim itself. */
  game: boolean
  /** The chosen folder is not where it was, or something else took its place. */
  missing: boolean
  deployed: ProfileRef | null
  managed: number
  released: string[]
  /** A new deployment of the same revision puts some files elsewhere. */
  outdated: boolean
  recovery: Recovery | null
}
/** Whether mods are in the folder. Their profile can be gone, if a backup does not have it. */
export const hasFiles = (state: DeploymentState | undefined) =>
  !!state && (!!state.deployed || state.managed > 0)
export type Change = {
  path: string
  operation: 'add' | 'replace' | 'remove' | 'restore' | 'unchanged'
  before: string | null
  after: string | null
  source: string | null
}
export type Issue = {
  code: string
  path: string
  message: string
  expected: string | null
  actual: string | null
  action: 'keep' | 'reclaim' | null
}
export type DeploymentPlan = {
  id: string
  kind: 'deploy' | 'purge'
  folder: string
  current: ProfileRef | null
  next: ProfileRef | null
  changes: Change[]
  blockers: Issue[]
}
export type DeploymentApi = {
  status: () => Promise<DeploymentState>
  choose: () => Promise<DeploymentState | null>
  preview: (target: Target | null) => Promise<DeploymentPlan>
  apply: (id: string) => Promise<DeploymentState>
  /** Without a path, this settles every issue of the plan that offers the action. */
  resolve: (id: string, path: string | null, action: 'keep' | 'reclaim') => Promise<DeploymentState>
  recover: (id: string) => Promise<DeploymentState>
  forget: () => Promise<DeploymentState>
  progress: (cb: (progress: Progress) => void) => Promise<() => void>
  /** Stops the task that is running, if it still can. That task then fails with CANCELLED. */
  cancel: () => Promise<void>
}
