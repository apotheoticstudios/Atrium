import type { Tool } from '../launcher'
import type { Draft, Plugin } from '../preview'
import type { Problem } from '../problems'
import type { Desk } from '../requests'
import type { Profile, Variant } from '../types'
import type { Option } from './advice'
import { turnedOn } from './changes'
import { stageOf } from './Downloads'
import { nexusId } from './format'
import type { Newer, Nexus, Wanted } from './nexus'
import type { Page } from './Sidebar'
import { count, list } from './words'

export const OUTDATED = 'OUTDATED_OUTPUT:'
export const LAST_RUN = 'LAST_RUN:'
const CLASH = 'CLASH:'
/** Before the name of the mod in Mod settings. */
const DAMAGED = 'DAMAGED_SETTINGS:'
export const PLUGIN = /\.es[mpl]$/i
/** Tools that make the animations of mods work. */
const BEHAVIOUR = ['pandora', 'nemesis', 'fnis']
/** SkyHUD: which preset is right, only the person knows. */
const CHOICE = 463
const SKSE = 30379
/** The page often has another file for this Skyrim. */
const REFIT = ['skse_version', 'skse_32_bit']
/** A newer version of the mod can be the right one. */
const UPDATES = ['skse_version', 'skse_32_bit', 'skse_damaged', 'archive_format', 'plugin_old']

/** What the button of a problem does. */
export type Way = {
  label: string
  title?: string
  /** Which one of several it takes, and why. */
  why?: string
  /** Why it cannot be used now. */
  off?: string
  /** It changes the profile, so a new check follows. */
  changes?: boolean
  /** It only opens the place where the person can solve it. */
  leads?: boolean
  /** The versions of a mod to turn on, the page to install or the newer files to get. None of
   * these needs a question. */
  enable?: string[]
  install?: number
  update?: Wanted[]
  /** The pages on Nexus Mods whose downloads belong to the problem. */
  pages?: number[]
  /** Several would do, and only the person knows which one is meant. A null draws a line. */
  choices?: ({ label: string; title?: string; go: () => unknown } | null)[]
  go: () => unknown
}

/** Tells the library which problems a button of Atrium solves. What is left is what the person
 * found out. */
export async function tellSolved(desk: Desk | undefined, id: string, all: [Problem, Way][]) {
  const keys = all.filter(([, way]) => !way.leads).map(([problem]) => problem.key)
  if (keys.length) await desk?.ask('helped', { id, keys }).catch(() => undefined)
}

/** Works out what solves a problem in one press, or where the person can solve it. */
export function fixesOf({
  variants,
  plugins,
  tools,
  running,
  held,
  nexus,
  updates,
  latest,
  change,
  go,
  run,
  reinstall,
  recover,
  update,
  find,
  report,
  settings,
  unclash,
}: {
  /** The newest versions come first. */
  variants: Map<string, Variant>
  plugins: Plugin[] | undefined
  tools: Tool[]
  /** The tools that are starting. */
  running: string[]
  /** Why none can start now. */
  held: string | undefined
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
  /** Makes everything again that Atrium itself made of the mods. */
  update: () => void
  /** Looks for the folder of Skyrim. */
  find: () => void
  /** Shows the last run of Skyrim. */
  report: () => void
  /** Opens Mod settings at this mod. */
  settings: (name: string) => void
  /** Takes back that two mods do not work together. */
  unclash: (one: string, other: string) => Promise<void>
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

  /** One of several is enough, so the one that is right for the profile, or a question. */
  function choiceOf(problem: Problem): Way {
    const options = problem.choices!.map(({ nexusMod, name, note, fits }): Option => ({
      id: nexusMod!,
      name,
      note,
      fits,
    }))
    const goOf = ({ id }: Option) => {
      const [ids] = here({ ...problem, page: id })
      return () => (ids ? enable([ids]) : nexus.install([id]))
    }
    const pages = options.map(({ id }) => id)
    const stage = pages.map((page) => stageOf(nexus, page)).find((stage) => stage)
    const off = stage && 'Atrium is installing it'
    const advice = nexus.advise(options)
    if (!advice) {
      const choices = options.map((option) => ({ label: option.name, go: goOf(option) }))
      return { label: stage ?? 'Choose one', off, pages, choices, go: () => {} }
    }
    const { option, why } = advice
    const [own] = here({ ...problem, page: option.id })
    return {
      label: stage ?? (own ? 'Enable' : 'Install'),
      title: own ? 'It is in the library' : 'Download it from Nexus Mods, with what it requires',
      why: `Recommended: ${option.name}, because ${why}.`,
      changes: !!own,
      ...{ off, pages, go: goOf(option) },
    }
  }
  function wayOf(problem: Problem): Way | undefined {
    if (problem.choices?.length) return choiceOf(problem)
    const way = solutionOf(problem)
    // Only the person knows whether this one is needed at all.
    return problem.need?.check && way ? { ...way, enable: undefined, install: undefined } : way
  }
  function solutionOf(problem: Problem): Way | undefined {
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
    if (newer.length && newer.every((one) => one)) {
      const update = mods.map((id, i): Wanted => {
        const { modId, name, author, category } = variants.get(id)!
        const { page, fileId, version } = newer[i]!
        return { id: page, file: fileId, about: { name, version, author, category }, as: modId }
      })
      return {
        label: 'Update',
        title: 'Nexus Mods has a newer version',
        pages: newer.map((one) => one!.page),
        update,
        go: () => nexus.getAll(update),
      }
    }
    const disable = (ids: string[]) => {
      const off = new Set(ids)
      const rows = latest().rows.map((row) =>
        off.has(row.variantId) ? { ...row, enabled: false } : row,
      )
      change({ rows })
    }
    const wrong = mods.flatMap((id) => variants.get(id) ?? [])
    const pages = wrong.flatMap((v) => nexusId(v.archive) ?? [])
    if (REFIT.includes(key) && nexus.api && nexus.runtime && pages.length) {
      const stage = pages.map((page) => stageOf(nexus, page)).find((stage) => stage)
      return {
        label: stage ?? 'Get the right file',
        title: `Look on Nexus Mods for files for Skyrim ${nexus.runtime}`,
        off: stage && 'Atrium is installing it',
        pages,
        go: () => nexus.refit(wrong, (none) => disable(none.map((v) => v.id))),
      }
    }
    if (key.startsWith(CLASH)) {
      const [one, other] = mods.map((id) => variants.get(id)?.modId ?? '')
      return {
        label: 'Choose one',
        changes: true,
        title: 'Choose which one to disable, or say that they work together',
        choices: [
          ...mods.map((id) => ({
            label: 'Disable ' + (variants.get(id)?.name ?? id),
            go: () => disable([id]),
          })),
          null,
          {
            label: 'They work together',
            title: 'Problems does not warn about these two any more, in any profile',
            go: () => unclash(one, other),
          },
        ],
        go: () => {},
      }
    }
    if (fix === 'disable') {
      const names = mods.map((id) => variants.get(id)?.name ?? id)
      return {
        label: 'Disable',
        changes: true,
        title: 'Disable ' + list(names, 12),
        go: () => disable(mods),
      }
    }
    if (fix === 'reinstall')
      return {
        label: key === 'SKYHUD_PRESET' ? 'Choose a preset' : 'Reinstall',
        title: 'Install the stored file again with other choices',
        go: () => reinstall(mods),
      }
    if (fix === 'update')
      return {
        label: 'Update',
        title: 'Make them again and deploy them',
        off: held,
        go: update,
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
                : held,
          go: () => run(tool.id),
        }
      return {
        label: 'Open Tools',
        leads: true,
        title: !tool
          ? 'Add the tool there first'
          : tool.status === 'undeployed'
            ? 'Deploy first, then run ' + tool.name
            : `Atrium can’t find ${tool.name}`,
        go: () => go('tools', tool?.id),
      }
    }

    const page = problem.page ?? need?.nexusMod
    // Without its version, nobody but the person knows which SKSE is right.
    if (page && (page === CHOICE || (page === SKSE && !nexus.runtime)))
      return { label: 'Show in Browse', leads: true, go: () => go('browse', String(page)) }
    if (page) {
      const pages = [page]
      const stage = stageOf(nexus, page)
      return {
        label: stage ?? 'Install',
        title: 'Download it from Nexus Mods, with what it requires',
        off: !nexus.api
          ? 'Open the desktop app to install mods'
          : stage && 'Atrium is installing it',
        install: page,
        pages,
        go: () => nexus.install(pages),
      }
    }

    if (key === 'Recovery') return { label: 'Recover', go: recover }
    if (key === 'Game folder')
      return { label: 'Find Skyrim', title: 'Look in the Steam libraries', go: find }
    if (key === 'Runtime' || key === 'Skyrim version')
      return { label: 'Open Settings', leads: true, go: () => go('settings', 'Game') }
    if (key.startsWith(LAST_RUN)) return { label: 'Show report', leads: true, go: report }
    if (key.startsWith(DAMAGED)) {
      const name = key.slice(DAMAGED.length)
      return { label: 'Open Mod settings', leads: true, go: () => settings(name) }
    }
    if (key === 'Plugins' || key === 'plugin_old' || PLUGIN.test(key)) {
      const own = mods[0] ?? plugins?.find((plugin) => plugin.name === key)?.variantId
      return { label: 'Show in Plugins', leads: true, go: () => go('plugins', own ?? undefined) }
    }
    // A mod that is needed can have left the library, so the one that needs it has to say
    // something else.
    if (mods.length || key === 'Files')
      return {
        label: 'Show in Mods',
        leads: true,
        go: () => go('mods', variants.get(mods[0])?.modId),
      }
    if (level === 'blocked')
      return { label: 'Open Conflicts', leads: true, go: () => go('conflicts') }
  }

  /** Everything that these ways do, each mod once. They are those that need no question. */
  function together(ways: Way[]) {
    const on = new Map(
      ways.flatMap(({ enable }) =>
        enable ? [[variants.get(enable[0])!.modId, enable] as const] : [],
      ),
    )
    const pages = [...new Set(ways.flatMap((way) => way.install ?? []))]
    const news = new Map(ways.flatMap(({ update = [] }) => update.map((own) => [own.file, own])))
    const parts = [
      on.size ? `enables ${count(on.size, 'mod')}` : '',
      news.size ? `updates ${count(news.size, 'mod')}` : '',
      pages.length
        ? `installs ${count(pages.length, 'mod')} from Nexus Mods, with what they require`
        : '',
    ]
    const text = list(parts.filter(Boolean))
    return {
      count: on.size + news.size + pages.length,
      title: text && text[0].toUpperCase() + text.slice(1),
      go: async () => {
        if (on.size) enable([...on.values()])
        if (news.size) await nexus.getAll([...news.values()])
        if (pages.length) await nexus.install(pages)
      },
    }
  }
  return { wayOf, together }
}
export type Fixes = ReturnType<typeof fixesOf>
