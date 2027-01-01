import type { Screen } from './screen'
import type { Target } from './types'

/** Tools that came with Atrium, by their kind. They open a window of Atrium. */
export const BESIDE = { clothing: true, outfits: true, looks: true, settings: true }
/** Whether Run only opens a window, which can be seen at any time. */
export const isOwn = ({ kind }: Tool) => !!kind && kind in BESIDE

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
  /** Undeployed is one from a mod that is not in the game folder yet. */
  status: 'ready' | 'missing' | 'unsupported' | 'undeployed'
  /** Which known tool it is. */
  kind?: string
  /** One text, as in a shortcut of Windows. */
  arguments: string
  /** What a known tool needs there. */
  suggested: string
  pinned: boolean
}
/** A tool that a mod of the profile has, and that is not in the list yet. */
export type ToolOffer = { kind: string; name: string }
export type LaunchState = {
  game: Installation | null
  platform: string
  data: ProfileData | null
  tools: Tool[]
  offers?: ToolOffer[]
  /** The page notes for which profile this is. */
  profile?: string
  /** Lists no more than 20 of the problems with files. */
  checks: Check[]
  /** How many problems block the launch, listed or not. */
  blockers: number
  report: string | null
}
export type LaunchAction =
  | { type: 'status' | 'choose' | 'detect' | 'demo' | 'bindDemo' | 'forget' | 'check' | 'addTool' }
  | { type: 'show' | 'import' | 'export'; group: Group }
  | { type: 'runTool' | 'removeTool' | 'findTool'; id: string }
  | { type: 'setUpTools'; kinds: string[] }
  | { type: 'renameTool'; id: string; name: string }
  | { type: 'setArguments'; id: string; arguments: string }
  | { type: 'pinTool'; id: string; pinned: boolean }
  | { type: 'orderTools'; ids: string[] }
  | { type: 'runGame'; skse: boolean; screen?: Screen }
export type LauncherApi = (
  target: Target | null,
  action: LaunchAction,
) => Promise<LaunchState | null>
