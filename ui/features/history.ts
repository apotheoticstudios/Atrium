import type { Difference, Event } from '../history'
import { count } from './words'

/** What the numbers in the record of a profile say. */
const numbers: [string, (n: number) => string][] = [
  ['added', (n) => count(n, 'mod') + ' added'],
  ['removed', (n) => count(n, 'mod') + ' removed'],
  ['on', (n) => count(n, 'mod') + ' enabled'],
  ['off', (n) => count(n, 'mod') + ' disabled'],
  ['updated', (n) => count(n, 'other version')],
  ['moved', (n) => count(n, 'mod') + ' moved'],
  ['rules', (n) => count(n, 'rule') + ' changed'],
  ['winners', (n) => count(n, 'file') + ' decided'],
  ['hidden', (n) => count(n, 'file') + ' hidden'],
  ['shown', (n) => count(n, 'file') + ' shown'],
  ['pluginsAdded', (n) => count(n, 'plugin') + ' added'],
  ['pluginsRemoved', (n) => count(n, 'plugin') + ' removed'],
  ['pluginsOn', (n) => count(n, 'plugin') + ' enabled'],
  ['pluginsOff', (n) => count(n, 'plugin') + ' disabled'],
  ['pluginsMoved', (n) => count(n, 'plugin') + ' moved'],
]
const actions: Record<string, string> = {
  created: 'Created',
  deleted: 'Deleted',
  restored: 'Restored',
  found: 'First record',
  'changed by Skyrim': 'Changed by Skyrim',
  'brought over': 'Brought over',
}
/** What an event did to a profile. */
export function profileWords({ details }: Event) {
  const action = String(details.action)
  const first = action === 'renamed' ? `Renamed from ${String(details.from)}` : actions[action]
  const all = numbers.flatMap(([key, say]) => (details[key] ? say(Number(details[key])) : []))
  return [...(first ? [first] : []), ...all].join(', ') || 'Changed'
}

/** How two moments of a profile differ, with the names behind each line. */
export function differences(d: Difference): { label: string; names: string[] }[] {
  const over = (rules: [string, string][]) => rules.map(([low, high]) => `${high} over ${low}`)
  const files = (all: [string, string][]) => all.map(([mod, path]) => `${path} of ${mod}`)
  return [
    { label: 'Mods added', names: d.mods.added },
    { label: 'Mods removed', names: d.mods.removed },
    { label: 'Mods enabled', names: d.mods.on },
    { label: 'Mods disabled', names: d.mods.off },
    { label: 'Versions', names: d.updated.map((u) => `${u.name} from ${u.from} to ${u.to}`) },
    { label: 'Mods moved', names: d.mods.moved },
    { label: 'Rules added', names: over(d.rulesAdded) },
    { label: 'Rules removed', names: over(d.rulesRemoved) },
    {
      label: 'File winners',
      names: d.winners.map(({ path, to }) => `${path}, ${to ?? 'by the order'}`),
    },
    { label: 'Files hidden', names: files(d.hidden) },
    { label: 'Files shown', names: files(d.shown) },
    { label: 'Plugins added', names: d.plugins.added },
    { label: 'Plugins removed', names: d.plugins.removed },
    { label: 'Plugins enabled', names: d.plugins.on },
    { label: 'Plugins disabled', names: d.plugins.off },
    { label: 'Plugins moved', names: d.plugins.moved },
  ].filter(({ names }) => names.length)
}
