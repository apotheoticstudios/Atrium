import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { useKept } from '../kept'
import type { LootApi, LootChange, LootReport } from '../loot'
import type { Plugin, PluginLine } from '../preview'
import type { Target } from '../types'
import { moved } from './changes'
import { failure, type Failure } from './failure'

/** Asks LOOT about the load order while Plugins is open. It only reads, until the person saves. */
export function useLoot({
  api,
  off,
  open,
  profile,
  check,
  plugins,
  save,
}: {
  api: LootApi | undefined
  /** Why LOOT cannot work here. */
  off: string | undefined
  open: boolean
  /** The ID of the open profile and the number of its last check. */
  profile: string | undefined
  check: number | undefined
  plugins: Plugin[] | undefined
  /** Saves what is open and says which profile that is. */
  save: () => Promise<Target>
}) {
  /** The last answer and what it is about. */
  const [known, setKnown] = useState<{ of: Plugin[]; report?: LootReport; failed?: Failure }>()
  const [auto, setAuto] = useKept('autosort', false)
  const [wanted, setWanted] = useState(false)
  const [busy, setBusy] = useState(false)
  useEffect(() => {
    setKnown(undefined)
    setWanted(false)
  }, [profile])
  const now = useRef({ check, plugins })
  now.current = { check, plugins }

  const ask = useCallback(
    async (change: LootChange | null) => {
      const target = await save()
      const { check, plugins } = now.current
      const report = await api!.ask(check!, target, change)
      setKnown({ of: plugins!, report })
      return report
    },
    [api, save],
  )
  const fresh = known && known.of === plugins ? known : undefined
  const waits = !!api && !off && open && !!plugins && !fresh
  const first = !known
  useEffect(() => {
    if (!waits) return
    const look = () =>
      void ask(null).catch((err) => {
        const failed = failure(err)
        // The next check is on its way then, and LOOT looks again after it.
        if (failed.code?.startsWith('STALE_') || now.current.plugins !== plugins) return
        setKnown((known) => ({ report: known?.report, of: plugins!, failed }))
      })
    // The library waits for LOOT, which would be in the way of turning several plugins off.
    const timer = setTimeout(look, first ? 0 : 800)
    return () => clearTimeout(timer)
  }, [waits, first, plugins, ask])

  const { order, problem } = fresh?.report ?? {}
  const { sorted, moves } = useMemo(() => {
    if (!order || !plugins) return {}
    const after = order.map((line) => line.name)
    // The plugins of disabled mods are not in there, and nothing moves because of them.
    const known = new Set(after)
    const before = plugins.flatMap(({ name }) => (known.has(name) ? name : []))
    return { sorted: arranged(plugins, order), moves: moved(before, after) }
  }, [order, plugins])
  const asked = wanted || auto

  return {
    off,
    /** The last answer, which can be about an older load order. */
    report: known?.report,
    failed: fresh?.failed,
    /** LOOT has not answered yet. */
    waits,
    /** The person wants to see the order that LOOT suggests. */
    asked,
    sort() {
      setWanted(true)
      // It tries again after a failure.
      if (fresh?.failed) setKnown({ ...fresh, of: [] })
    },
    /** Why there is no order. */
    problem: asked ? (problem ?? undefined) : undefined,
    done: !!moves && !moves.size,
    /** An order that waits for a decision, and what moves in it. */
    offer: asked && sorted && moves?.size ? { plugins: sorted, moves } : undefined,
    applied: () => setWanted(false),
    discard() {
      setWanted(false)
      // It would come back with the next change.
      setAuto(false)
    },
    auto,
    setAuto,
    busy,
    /** Changes the rules. If they then contradict each other, `back` takes that back. */
    async change(change: LootChange, back?: LootChange) {
      setBusy(true)
      try {
        const old = known?.report?.problem
        const { problem } = await ask(change)
        if (!back || !problem || old) return
        await ask(back)
        throw { message: problem }
      } finally {
        setBusy(false)
      }
    },
    async update() {
      setBusy(true)
      try {
        const changed = await api!.update()
        // What went wrong can be the old list.
        setKnown((known) => known && { ...known, of: [] })
        return changed
      } finally {
        setBusy(false)
      }
    },
  }
}
export type Loot = ReturnType<typeof useLoot>

/** The list in the order of LOOT. What LOOT does not see stays in its place. */
export function arranged(plugins: Plugin[], order: PluginLine[]) {
  const byName = new Map(plugins.map((plugin) => [plugin.name, plugin]))
  const sorted = order.flatMap(({ name }) => byName.get(name) ?? [])
  const known = new Set(sorted)
  const next = sorted.values()
  const list = plugins.map((plugin) => (known.has(plugin) ? next.next().value! : plugin))
  // The numbers stay where they are, one row of them for each kind.
  const numbers = [false, true].map((light) =>
    plugins
      .filter((plugin) => plugin.index && plugin.light === light)
      .map((plugin) => plugin.index)
      .values(),
  )
  return list.map((plugin) =>
    plugin.index ? { ...plugin, index: numbers[Number(plugin.light)].next().value! } : plugin,
  )
}

export type Part = { text: string; url?: string }
/** The words and links of a Markdown text. Everything else about it goes away. */
export function parts(markdown: string): Part[] {
  const plain = (text: string) =>
    text
      .replace(/(?<!\\)(\*\*|__|`)/g, '')
      .replace(/(^|[^\w\\])[*_](\S[^*_\\]*)[*_](?!\w)/g, '$1$2')
      .replace(/\\([^\w\s]|_)/g, '$1')
  const found: Part[] = []
  let end = 0
  for (const link of markdown.matchAll(/\[([^\]]+)\]\((https?:\/\/[^)\s]+)\)/g)) {
    if (link.index > end) found.push({ text: plain(markdown.slice(end, link.index)) })
    found.push({ text: plain(link[1]), url: link[2] })
    end = link.index + link[0].length
  }
  if (end < markdown.length) found.push({ text: plain(markdown.slice(end)) })
  return found
}
export const plain = (markdown: string) =>
  parts(markdown)
    .map((part) => part.text)
    .join('')
