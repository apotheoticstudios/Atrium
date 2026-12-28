import type { PluginLine } from './preview'
import type { Target } from './types'

/** `text` is Markdown from the internet. */
export type LootMessage = { level: 'error' | 'warning' | 'say'; text: string }
export type Group = { name: string; after: string[] }
export type Rule = { group: string | null; after: string[] }
/** What a collection says about a plugin or a group. */
export type Collected = Rule & { collection: string }
export type Advice = {
  name: string
  group: string
  /** The most serious ones first. */
  messages: LootMessage[]
  /** What the person changed. */
  rule: Rule | null
  collected: Collected[]
}
export type LootReport = {
  /** The complete order that LOOT suggests, or null if it cannot sort. Then `problem` says why. */
  order: PluginLine[] | null
  problem: string | null
  /** About the setup as a whole. */
  messages: LootMessage[]
  plugins: Advice[]
  /** All groups, and those that the person made or added to. */
  groups: Group[]
  ownGroups: Group[]
  /** Whether the person's rules are for this profile alone. */
  ownRules: boolean
  collectedGroups: Collected[]
  /** When the masterlist is from. */
  updated: number
}
export type LootChange =
  /** An empty rule removes the old one. */
  | { type: 'rule'; plugin: string; group: string | null; after: string[] }
  /** Replaces all groups of the person. */
  | { type: 'groups'; groups: Group[] }
  | { type: 'reset' }
  | { type: 'own'; on: boolean }
export type LootApi = {
  /** Saves a change to the rules first. `id` is the last check of the saved profile. */
  ask: (id: number, target: Target, change: LootChange | null) => Promise<LootReport>
  /** Gets the newest masterlist and says whether it is another one. */
  update: () => Promise<boolean>
}
