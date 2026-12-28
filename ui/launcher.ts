import type { Target } from './types'

export type Group = 'saves' | 'ini' | 'plugins' | 'output'
export type GroupInfo = {
  group: Group
  files: number
  bytes: number
  /** Why this folder cannot be counted or copied. */
  problem: string | null
}
export type ProfileData = { folder: string; groups: GroupInfo[] }
export type Installation = {
  folder: string
  runtime: string | null
  source: 'steam' | 'gog' | 'epic' | 'manual' | 'demo'
  skse: boolean
  valid: boolean
}
export type Check = { label: string; detail: string; level: 'ok' | 'warning' | 'blocked' }
export type Tool = {
  id: string
  name: string
  path: string
  status: 'ready' | 'missing' | 'unsupported'
  /** Which known tool it is. */
  kind?: string
  /** One text, as in a shortcut of Windows. */
  arguments: string
  /** What a known tool needs there. */
  suggested: string
  pinned: boolean
}
export type LaunchState = {
  game: Installation | null
  platform: string
  data: ProfileData | null
  tools: Tool[]
  /** Lists no more than 20 of the problems with files. */
  checks: Check[]
  /** How many problems block the launch, listed or not. */
  blockers: number
  report: string | null
}
export type LaunchAction =
  | { type: 'status' | 'choose' | 'detect' | 'demo' | 'bindDemo' | 'forget' | 'check' | 'addTool' }
  | { type: 'show' | 'import' | 'export'; group: Group }
  | { type: 'runTool' | 'removeTool'; id: string }
  | { type: 'renameTool'; id: string; name: string }
  | { type: 'setArguments'; id: string; arguments: string }
  | { type: 'pinTool'; id: string; pinned: boolean }
  | { type: 'orderTools'; ids: string[] }
  | { type: 'runGame'; skse: boolean }
export type LauncherApi = (
  target: Target | null,
  action: LaunchAction,
) => Promise<LaunchState | null>
