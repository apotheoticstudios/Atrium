import type { Advice, Group, LootApi, LootChange, LootReport, Rule } from '../loot'
import type { Plugin, PluginLine } from '../preview'

export const plugin = (name: string, more: Partial<Plugin> = {}): Plugin => ({
  ...{ name, enabled: true, index: null, master: false, light: false, fixed: false },
  ...{ masters: [], missing: [], variantId: null, problem: null, modOff: false },
  ...more,
})
/** Plugins as the desktop keeps them. The bridge has none, because it has no mods with any. */
export function shelf(list: Plugin[]) {
  const saves: PluginLine[][] = []
  return {
    saves,
    get: () => list,
    plugins: async (order: PluginLine[] | null) => {
      if (order) {
        saves.push(order)
        const byName = new Map(list.map((p) => [p.name, p]))
        const own = order.map(({ name, enabled }) => ({ ...byName.get(name)!, enabled }))
        const rest = list.filter((p) => !order.some(({ name }) => name === p.name))
        list = [...rest, ...own]
      }
      return [...list]
    },
  }
}

/** A stand-in for LOOT, which the bridge does not have. It only knows the rules of the person. */
export function madeUpLoot(plugins: () => Plugin[], more: Partial<LootReport> = {}) {
  const asked: (LootChange | null)[] = []
  const rules = new Map<string, Rule>()
  let own = false
  let groups: Group[] = []
  const listed: Group[] = more.groups ?? [
    { name: 'default', after: [] },
    { name: 'Late Loaders', after: ['default'] },
  ]
  const loot: LootApi = {
    async ask(_, __, change) {
      asked.push(change)
      if (change?.type === 'rule') {
        const { plugin, group, after } = change
        if (group || after.length) rules.set(plugin, { group, after })
        else rules.delete(plugin)
      } else if (change?.type === 'groups') groups = change.groups
      else if (change?.type === 'own') own = change.on
      else if (change) {
        rules.clear()
        groups = []
      }
      // Those of disabled mods are not there for LOOT.
      const names = plugins().flatMap((p) => (p.modOff ? [] : p.name))
      let problem: string | null = null
      for (const [name, { after }] of rules)
        for (const other of after) {
          if (rules.get(other)?.after.includes(name))
            problem = `LOOT cannot sort, because these rules contradict each other: ${name} before ${other} (your rule), ${other} before ${name} (your rule).`
          const at = names.indexOf(name)
          if (at < 0 || at > names.indexOf(other)) continue
          names.splice(names.indexOf(other) + 1, 0, name)
          names.splice(at, 1)
        }
      const enabled = new Map(plugins().map((p) => [p.name, p.enabled]))
      const all = new Map(listed.map((group) => [group.name, [...group.after]]))
      for (const { name, after } of groups) all.set(name, [...(all.get(name) ?? []), ...after])
      return {
        ...{ messages: [], collectedGroups: [], updated: Date.UTC(2026, 11, 21) },
        ...more,
        ...{ problem, ownRules: own, ownGroups: groups },
        order: problem ? null : names.map((name) => ({ name, enabled: enabled.get(name)! })),
        plugins: plugins().map(({ name }): Advice => {
          const known = more.plugins?.find((advice) => advice.name === name)
          const rule = rules.get(name) ?? null
          const group = rule?.group ?? known?.group ?? 'default'
          return { ...{ name, messages: [], collected: [] }, ...known, group, rule }
        }),
        groups: [...all].map(([name, after]) => ({ name, after })),
      }
    },
    update: async () => true,
  }
  return { ...loot, asked }
}
