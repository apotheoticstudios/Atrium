import type { Tool } from '../launcher'
import type { Draft, Plugin } from '../preview'
import type { Problem } from '../problems'
import type { Profile, Variant } from '../types'
import { turnedOn } from './changes'
import { again } from './Downloads'
import { going, type Newer, type Nexus } from './nexus'
import type { Page } from './Sidebar'
import { count, list } from './words'

export const OUTDATED = 'OUTDATED_OUTPUT:'
export const LAST_RUN = 'LAST_RUN:'
export const PLUGIN = /\.es[mpl]$/i
/** Tools that make the animations of mods work. */
const BEHAVIOUR = ['pandora', 'nemesis', 'fnis']
/** SKSE and SkyHUD: which file or preset is right, only the person knows. */
const CHOICE = [30379, 463]
/** A newer version of the mod can be the right one. */
const UPDATES = ['skse_version', 'skse_32_bit', 'skse_damaged', 'archive_format', 'plugin_old']

/** What the button of a problem does. */
export type Way = {
  label: string
  title?: string
  /** Why it cannot be used now. */
  off?: string
  /** It changes the profile, so a new check follows. */
  changes?: boolean
  /** The versions of a mod to turn on, or the page to install, which needs no question. */
  enable?: string[]
  install?: number
  /** The pages on Nexus Mods whose downloads belong to the problem. */
  pages?: number[]
  /** Several would do, and only the person knows which one is meant. */
  choices?: { label: string; go: () => void }[]
  go: () => unknown
}

/** Works out what solves a problem in one press, or where the person can solve it. */
export function fixesOf({
  variants,
  plugins,
  tools,
  running,
  nexus,
  updates,
  latest,
  change,
  go,
  run,
  reinstall,
  recover,
  find,
  report,
}: {
  /** The newest versions come first. */
  variants: Map<string, Variant>
  plugins: Plugin[] | undefined
  tools: Tool[]
  /** The tools that are starting. */
  running: string[]
  nexus: Nexus
  updates: Map<string, Newer>
  /** The profile with every change so far. */
  latest: () => Profile
  change: (next: Partial<Draft>) => void
  go: (page: Page, at?: string) => void
  run: (tool: string) => void
  /** Opens the stored ZIPs of these versions. */
  reinstall: (ids: string[]) => Promise<void>
  recover: () => void
  /** Looks for the folder of Skyrim. */
  find: () => void
  /** Shows the last run of Skyrim. */
  report: () => void
}) {
  /** The versions of each mod in the library, and the mods of each page on Nexus Mods. */
  let known: { mods: Map<string, string[]>; pages: Map<number, Set<string>> } | undefined
  function library() {
    if (known) return known
    known = { mods: new Map(), pages: new Map() }
    for (const { id, modId, archive } of variants.values()) {
      const page = archive?.nexus?.modId
      known.mods.set(modId, [...(known.mods.get(modId) ?? []), id])
      if (page) known.pages.set(page, (known.pages.get(page) ?? new Set()).add(modId))
    }
    return known
  }
  /** The mods in the library that would help, each with the versions that do. */
  function here({ need, page, mods }: Problem) {
    const all = library()
    if (need?.modId) return [all.mods.get(need.modId) ?? []].filter((ids) => ids.length)
    const wanted = page ?? need?.nexusMod
    const families = wanted
      ? (all.pages.get(wanted) ?? [])
      : new Set(mods.flatMap((id) => variants.get(id)?.modId ?? []))
    return [...families].map((modId) =>
      all.mods
        .get(modId)!
        .filter((id) =>
          wanted ? variants.get(id)!.archive?.nexus?.modId === wanted : mods.includes(id),
        ),
    )
  }
  const enable = (all: string[][]) =>
    change({ rows: all.reduce((rows, ids) => turnedOn(rows, ids, variants), latest().rows) })

  function wayOf(problem: Problem): Way | undefined {
    const { key, level, fix, mods, need } = problem
    if (fix === 'enable') {
      const all = here(problem)
      const [ids] = all
      const way = { label: 'Enable', changes: true }
      if (all.length === 1) return { ...way, enable: ids, go: () => enable([ids]) }
      if (all.length) {
        const choices = all.map((ids) => ({
          label: variants.get(ids[0])!.name,
          go: () => enable([ids]),
        }))
        return { ...way, choices, go: () => {} }
      }
    }
    const newer = UPDATES.includes(key)
      ? mods.map((id) => updates.get(variants.get(id)?.modId ?? ''))
      : []
    if (newer.length && newer.every((one) => one))
      return {
        label: 'Update',
        title: 'Nexus Mods has a newer version',
        pages: newer.map((one) => one!.page),
        go: () =>
          mods.forEach((id, i) => {
            const { modId, name, author, category } = variants.get(id)!
            const { page, fileId, version } = newer[i]!
            void nexus.get({
              id: page,
              file: fileId,
              about: { name, version, author, category },
              as: modId,
            })
          }),
      }
    if (fix === 'disable') {
      const off = new Set(mods)
      const names = mods.map((id) => variants.get(id)?.name ?? id)
      return {
        label: 'Disable',
        changes: true,
        title: 'Turns off ' + list(names, 12),
        go: () => {
          const { rows } = latest()
          change({
            rows: rows.map((row) => (off.has(row.variantId) ? { ...row, enabled: false } : row)),
          })
        },
      }
    }
    if (fix === 'reinstall')
      return {
        label: key === 'SKYHUD_PRESET' ? 'Choose a preset' : 'Reinstall',
        title: 'Install the stored file again with other choices',
        go: () => reinstall(mods),
      }
    if (fix === 'run') {
      const kinds = key.startsWith(OUTDATED) ? [key.slice(OUTDATED.length)] : BEHAVIOUR
      const own = tools.filter((tool) => kinds.includes(tool.kind ?? ''))
      const tool = own.find((tool) => tool.status === 'ready') ?? own[0]
      if (tool?.status === 'ready' || tool?.status === 'unsupported')
        return {
          label: 'Run',
          title: 'Run ' + tool.name,
          off:
            tool.status === 'unsupported'
              ? tool.name + ' does not run on this PC'
              : running.includes(tool.id)
                ? tool.name + ' is starting'
                : undefined,
          go: () => run(tool.id),
        }
      return {
        label: 'Open Tools',
        title: tool ? `Atrium can’t find ${tool.name}` : 'Add the tool there first',
        go: () => go('tools', tool?.id),
      }
    }

    const page = problem.page ?? need?.nexusMod
    if (page && CHOICE.includes(page))
      return { label: 'Show in Browse', go: () => go('browse', String(page)) }
    if (page) {
      const load = nexus.loads?.find(
        (load) => load.modId === page && (going(load) || load.state === 'finished'),
      )
      const pages = [page]
      if (load?.state === 'finished')
        return { label: 'Import', pages, go: () => nexus.act(again(load)) }
      if (load)
        return { label: 'Cancel', pages, go: () => nexus.act({ type: 'remove', id: load.id }) }
      return {
        label: 'Install',
        title: 'Downloads it from Nexus Mods',
        off: nexus.api ? undefined : 'Open the desktop app to install mods',
        install: page,
        pages,
        go: () => nexus.install(pages),
      }
    }

    if (key === 'Recovery') return { label: 'Recover', go: recover }
    if (key === 'Game folder')
      return { label: 'Find Skyrim', title: 'Look in the Steam libraries', go: find }
    if (key === 'Runtime' || key === 'Skyrim version')
      return { label: 'Open Settings', go: () => go('settings') }
    if (key.startsWith(LAST_RUN)) return { label: 'Show report', go: report }
    if (key === 'Plugins' || key === 'plugin_old' || PLUGIN.test(key)) {
      const own = mods[0] ?? plugins?.find((plugin) => plugin.name === key)?.variantId
      return { label: 'Show in Plugins', go: () => go('plugins', own ?? undefined) }
    }
    // A mod that is needed can have left the library, so the one that needs it has to say
    // something else.
    if (mods.length || key === 'Files')
      return { label: 'Show in Mods', go: () => go('mods', variants.get(mods[0])?.modId) }
    if (level === 'blocked') return { label: 'Open Conflicts', go: () => go('conflicts') }
  }

  /** Everything that these ways do, each mod once. They are those that need no question. */
  function together(ways: Way[]) {
    const on = new Map(
      ways.flatMap(({ enable }) =>
        enable ? [[variants.get(enable[0])!.modId, enable] as const] : [],
      ),
    )
    const pages = [...new Set(ways.flatMap((way) => way.install ?? []))]
    const parts = [
      on.size ? `enables ${count(on.size, 'mod')}` : '',
      pages.length ? `installs ${count(pages.length, 'mod')} from Nexus Mods` : '',
    ]
    const text = parts.filter(Boolean).join(' and ')
    return {
      count: on.size + pages.length,
      title: text && text[0].toUpperCase() + text.slice(1),
      go: async () => {
        if (on.size) enable([...on.values()])
        if (pages.length) await nexus.install(pages)
      },
    }
  }
  return { wayOf, together }
}
export type Fixes = ReturnType<typeof fixesOf>
