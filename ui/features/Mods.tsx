import { memo, useEffect, useMemo, useRef, useState } from 'react'
import { Arrow, Icon } from '../icons'
import type { Draft, Plugin, Report } from '../preview'
import type { Needs, ProblemsApi } from '../problems'
import type { Section } from '../requests'
import type { LibraryApi, Profile, Row, Target, Variant, Workspace } from '../types'
import type { Change } from './changes'
import { Clashes } from './Clashes'
import type { Conflicts } from './pairs'
import { Dialog, Menu, menuAt, type MenuAt } from './Dialog'
import { land, useDrag, type Grip } from './drag'
import { Empty } from './Empty'
import { failure } from './failure'
import { bytes, nexusId, space } from './format'
import { families, Version, type Assign } from './Library'
import { useList, type Column } from './List'
import { ModDetails } from './ModDetails'
import type { Notes } from './notes'
import { hint } from './Hint'
import type { Newer, Nexus } from './nexus'
import { NameSection } from './NameSection'
import { walk } from './select'
import { endOf, landing, layout, moveLine, split, step, type Line } from './sections'
import type { Page } from './Sidebar'
import { idOf, useDetails, Versions } from './Versions'
import { count, list as listed } from './words'

/** What every screen about the open profile gets. */
export type Shown = {
  data: Workspace
  /** The open profile as it is on screen, which can be ahead of what is saved. */
  profile: Profile
  variants: Map<string, Variant>
  conflicts: Conflicts
  /** The load order, once it is known. */
  plugins: Plugin[] | undefined
  report: Report | undefined
  /** The item that another screen wants to show here. */
  at: string | undefined
  go: (page: Page, at?: string) => void
  /** Changes the profile, as one step for Undo. */
  change: (next: Partial<Draft> & { sections?: Section[] }) => void
  notes: Notes
  /** Asks for the names, notes and so on of these mods. Missing without the desktop app. */
  editMods: ((modIds: string[]) => void) | undefined
  /** Shows the files of a version in Explorer. */
  openFolder: ((variantId: string) => void) | undefined
  /** What a button does that shows the settings of a mod, by their names there. Missing without the tool. */
  openSettings: ((name: string) => void) | undefined
}

type Item = {
  row: Row
  mod: Variant
  i: number
  plugins: string
  changes: string
  mark: string
  note: string
}
const words: Record<Change, string> = {
  add: 'Added',
  moved: 'Moved',
  replace: 'Other version',
  on: 'Enabled',
  off: 'Disabled',
}
const columns: Column<Item>[] = [
  { label: '', name: 'Move' },
  { label: 'Status', value: ({ row }) => (row.enabled ? 'Active' : 'Disabled') },
  { label: '#', name: 'Order', tip: 'Mod order. Later mods win', home: true },
  { label: 'Name', find: 'Search mods', value: ({ mod }) => mod.name },
  { label: 'Plugins', grow: true, value: ({ plugins }) => plugins },
  { label: 'Changes', grow: true, value: ({ changes }) => changes },
  { label: 'Category', grow: true, value: ({ mod }) => mod.category },
  { label: 'Author', grow: true, value: ({ mod }) => mod.author },
  { label: 'Version', grow: true, value: ({ mod }) => mod.version },
  {
    label: 'Size',
    tip: 'Sort by size. This version, with the file it came in',
    grow: true,
    value: ({ mod }) => (mod.archive ? space([mod]) : undefined),
  },
]
/** What the mods are for that Atrium makes itself, by the file they are from. */
const puts = (tool: string, into = 'the game') =>
  `Made by Atrium. It puts what you chose in ${tool} into ${into}.`
const made: Record<string, string> = {
  'Files that Clothing wrote': puts('NPC clothing'),
  'Files that Looks wrote': puts('NPC looks'),
  'Files that Outfits wrote': puts('Outfit builder'),
  'Files that Mod settings wrote': puts('Mod settings', 'every save'),
  'Settings that were changed in Atrium':
    'Made by Atrium, to share what you changed in Mod settings.',
}
const text = ({ mod, plugins, mark, note }: Item) => [mod.name, plugins, mark, note].join(' ')

/** The names of the plugins that each version has in the load order. */
export function pluginsByMod(plugins: Plugin[] | undefined) {
  const own = new Map<string, Plugin[]>()
  for (const plugin of plugins ?? []) {
    if (!plugin.variantId) continue
    const list = own.get(plugin.variantId)
    if (list) list.push(plugin)
    else own.set(plugin.variantId, [plugin])
  }
  return own
}

/** The active mods that would miss something without this one, and those that need them in turn. */
export function dependants(
  id: string,
  rows: Row[],
  variants: Map<string, Variant>,
  plugins: Plugin[] | undefined,
  needs: Record<string, Needs>,
) {
  const own = pluginsByMod(plugins)
  const mods = rows.filter((row) => row.enabled).map((row) => variants.get(row.variantId)!)
  const pages = new Set(mods.map((mod) => nexusId(mod.archive)))
  const found = new Set([id])
  // The set grows while this goes over it.
  for (const next of found) {
    const mod = variants.get(next)!
    const page = nexusId(mod.archive)
    const names = new Set(own.get(next)?.map((plugin) => plugin.name))
    for (const other of mods) {
      const { own: said = [], page: shown = [] } = needs[other.modId] ?? {}
      const asks = [...said, ...shown].some(
        (need) =>
          !need.optional &&
          !need.check &&
          (need.modId ? need.modId === mod.modId : !!page && need.nexusMod === page) &&
          // Another one can do the same job.
          (need.choice == null ||
            !shown.some(
              ({ choice, nexusMod }) =>
                choice === need.choice && nexusMod !== page && nexusMod && pages.has(nexusMod),
            )),
      )
      // Another mod of the same page can be what is meant, but that is not certain.
      if (
        asks ||
        own.get(other.id)?.some((p) => p.enabled && p.masters.some((master) => names.has(master)))
      )
        found.add(other.id)
    }
  }
  found.delete(id)
  return mods.filter((mod) => found.has(mod.id))
}

export function Mods({
  changes,
  api,
  problems,
  save,
  nexus,
  updates,
  assign,
  reinstall,
  sections,
  arrange,
  ...shown
}: Shown & {
  changes?: Map<string, Change[]>
  api?: LibraryApi
  problems?: ProblemsApi
  save: () => Promise<Target>
  nexus: Nexus
  /** What Nexus Mods has newer, by the `modId` of the mod. */
  updates: Map<string, Newer>
  assign: Assign
  /** Opens the stored files of these versions again. */
  reinstall: (ids: string[]) => Promise<void>
  /** The headings of the list, once they are known. */
  sections: Section[] | undefined
  /** Keeps other headings without a step for Undo. */
  arrange: (sections: Section[]) => void
}) {
  const { profile, variants, plugins, at, go, change, notes, editMods, openFolder } = shown
  const { rows } = profile
  const table = useRef<HTMLDivElement>(null)
  const [menu, setMenu] = useState<{ at: MenuAt; id: string } | null>(null)
  /** What mods need, read each time that a menu opens. */
  const [needs, setNeeds] = useState<Record<string, Needs> | string>()
  useEffect(() => {
    if (!menu) return
    let wanted = true
    setNeeds(undefined)
    Promise.resolve(problems?.needs() ?? {}).then(
      (all) => wanted && setNeeds(all),
      (err) => wanted && setNeeds(failure(err).message),
    )
    return () => void (wanted = false)
  }, [menu, problems])
  const [detailed, setDetailed] = useState<string | null>(null)
  /** The mod whose versions are open. */
  const [choosing, setChoosing] = useState<string | null>(null)
  /** The mod whose window about mods that it does not work with is open. */
  const [clashing, setClashing] = useState<Variant | null>(null)
  const [said, setSaid] = useState('')
  /** The heading with this menu, and the line that gets a new one or whose name changes. */
  const [asked, setAsked] = useState<{ at: MenuAt; line: number } | null>(null)
  const [naming, setNaming] = useState<number | null>(null)
  const items = useMemo(() => {
    const own = pluginsByMod(plugins)
    return rows.map((row, i): Item => {
      const mod = variants.get(row.variantId)!
      return {
        row,
        mod,
        i,
        plugins: (own.get(mod.id) ?? []).map((p) => p.name).join('\n'),
        changes: (changes?.get(mod.modId) ?? []).join(' '),
        mark: notes[mod.modId]?.mark ?? '',
        note: notes[mod.modId]?.note ?? '',
      }
    })
  }, [rows, variants, plugins, changes, notes])
  const list = useList('mods', columns, items, text, 'mods ' + profile.id)
  const free = list.sorted || !!list.query
  const family = (row: Row) => variants.get(row.variantId)!.modId
  /** The list with its headings. Its numbers are the ones that rows carry. */
  const lines = useMemo(() => layout(rows, sections ?? [], family), [rows, variants, sections])
  const headed = !free && !!sections?.length
  const put = (next: Line[]) => {
    const { rows, sections: own } = split(next, family)
    change(sections?.length || own.length ? { rows, sections: own } : { rows })
  }
  const drag = useDrag(
    table,
    lines.length,
    (from, to, byKey) => {
      const { section, row } = lines[from]
      const next = moveLine(lines, from, to >= from ? to + 1 : to)
      const { at } = next
      const above = section
        ? undefined
        : next.lines
            .slice(0, at)
            .filter((l) => l.section)
            .at(-1)
      // Whoever moves it with the keys wants to see where it is.
      if (byKey && above?.section?.closed)
        next.lines[next.lines.indexOf(above)] = { section: { ...above.section, closed: false } }
      put(next.lines)
      const place = next.lines.slice(0, at + 1).filter((line) => line.row).length
      const name = section?.name ?? variants.get(row!.variantId)!.name
      setSaid(
        section
          ? `${name} moved behind ${count(place, 'mod')}`
          : `${name} moved to position ${place} of ${rows.length}` +
              (above?.section ? ', in ' + above.section.name : ''),
      )
      return at
    },
    {
      land: (from, gap) => landing(lines, from, gap),
      step: (from, key) => step(lines, from, key),
    },
  )
  const { grip } = drag
  // Another screen asked for one of the mods, which can be in a closed section.
  const ready = !!sections
  useEffect(() => {
    if (!at) return
    const line = lines.findIndex(({ row }) => row && family(row) === at)
    const above = lines.slice(0, Math.max(0, line)).filter(({ section }) => section)
    const own = above.at(-1)?.section
    if (own?.closed) flip([own], false)
    requestAnimationFrame(() => {
      const row = table.current?.querySelector(`[data-mod="${CSS.escape(at)}"]`)
      row?.scrollIntoView?.({ block: 'center' })
      row?.querySelector<HTMLElement>('.at-state')?.focus()
    })
  }, [at, ready])

  if (!rows.length)
    return (
      <Empty text="This profile has no mods.">
        <button className="at-btn t-strong primary" onClick={() => go('library')}>
          Open Library
        </button>
      </Empty>
    )
  const toggle = (id: string) =>
    change({
      rows: rows.map((row) => (row.variantId === id ? { ...row, enabled: !row.enabled } : row)),
    })
  const rowOf = (target: EventTarget) => (target as Element).closest<HTMLElement>('.at-mod[data-i]')
  const lineOf = (row: HTMLElement) => lines[Number(row.dataset.i)]
  const chosen = menu && items.find(({ mod }) => mod.id === menu.id)
  const needing =
    chosen && typeof needs === 'object'
      ? dependants(chosen.mod.id, rows, variants, plugins, needs)
      : []
  const places = new Map(lines.map(({ row }, i) => [row?.variantId, i]))
  function flip(which: Section[], closed: boolean) {
    const own = lines.flatMap(({ section }) => (section ? [section] : []))
    const next = split(lines, family).sections
    arrange(next.map((s, i) => (which.includes(own[i]) ? { ...s, closed } : s)))
  }
  const heading = asked && lines[asked.line]?.section
  const all = lines.flatMap(({ section }) => (section ? [section] : []))
  /** Closed sections hide lines, and nothing can land in front of one of those. */
  let last = lines.length - 1
  if (headed) while (last > 0 && lines[last].row && above(last)?.closed) last--
  function above(at: number) {
    while (at >= 0 && lines[at].row) at--
    return lines[at]?.section
  }
  const look = (line: number) =>
    land(drag.landing === lines.length ? last + 1 : drag.landing, line, last + 1)
  const mod = ({ row, mod, i, plugins, changes, mark, note }: Item, line: number) => (
    <ModRow
      key={mod.modId}
      mod={mod}
      on={row.enabled}
      i={i}
      line={line}
      {...{ plugins, changes, mark, note, grip }}
      newer={updates.get(mod.modId)?.version}
      look={(menu?.id === mod.id ? ' hover' : '') + look(line)}
    />
  )
  function inSections() {
    let closed = false
    let i = 0
    return lines.map(({ section }, line) => {
      if (!section) {
        const item = items[i++]
        return closed ? null : mod(item, line)
      }
      closed = section.closed
      return (
        <div
          key={'section ' + line}
          role="row"
          className={'at-mod sec' + (asked?.line === line ? ' hover' : '') + look(line)}
          data-i={line}
        >
          <span role="cell" className="grip">
            <button
              className="at-grip"
              aria-label={'Move section ' + section.name}
              {...hint('Drag, or press Alt with ↑ or ↓. Its mods come along')}
              {...grip}
            >
              <Icon name="grip" />
            </button>
          </span>
          <span role="cell" className="path">
            <button className="at-open" aria-label={section.name} aria-expanded={!closed}>
              <Arrow />
            </button>
            <b className="t-strong" data-hint={section.name}>
              {section.name}
            </b>
            <span className="t-small muted">
              {(endOf(lines, line) - line - 1).toLocaleString('en-US')}
            </span>
          </span>
        </div>
      )
    })
  }
  return (
    <>
      <div
        ref={table}
        role="table"
        aria-label="Mod order"
        className={'at-sheet table at-mods at-modlist' + (free ? ' resorted' : '')}
        style={list.style}
        onClick={(e) => {
          const row = rowOf(e.target)
          const { section, row: own } = row ? lineOf(row) : {}
          if (section && !(e.target as Element).closest('.at-grip'))
            flip([section], !section.closed)
          if (own && (e.target as Element).closest('.at-state')) toggle(own.variantId)
        }}
        onDoubleClick={(e) => {
          if ((e.target as Element).closest('button')) return
          const own = rowOf(e.target) && lineOf(rowOf(e.target)!).row
          if (own) setDetailed(own.variantId)
        }}
        onKeyDown={(e) =>
          walk(e, (button, line) =>
            line.querySelector(button.matches('.at-grip') ? '.at-grip' : '.at-state, .at-open'),
          )
        }
        onContextMenu={(e) => {
          const row = rowOf(e.target)
          if (!row) return
          e.preventDefault()
          const own = lineOf(row).row
          const focus = row.querySelector<HTMLElement>(own ? '.at-state' : '.at-open')!
          const at = menuAt(e, row, focus)
          if (own) setMenu({ at, id: own.variantId })
          else setAsked({ at, line: Number(row.dataset.i) })
        }}
      >
        {list.head}
        {headed ? inSections() : list.shown.map((item) => mod(item, places.get(item.mod.id)!))}
        {!list.shown.length && <p className="at-none t-small">No mods match.</p>}
      </div>
      <span className="sr" role="status">
        {said}
      </span>
      {menu && chosen && (
        <Menu
          at={menu.at}
          id="at-modmenu"
          label={chosen.mod.name}
          close={() => setMenu(null)}
          items={[
            { label: 'Details', go: () => setDetailed(menu.id) },
            { label: 'Versions', go: () => setChoosing(chosen.mod.modId) },
            ...(openFolder
              ? [
                  {
                    label: 'Open folder',
                    title: 'The files of this version',
                    go: () => openFolder(menu.id),
                  },
                ]
              : []),
            ...(editMods ? [{ label: 'Edit', go: () => editMods([chosen.mod.modId]) }] : []),
            {
              label: 'Reinstall',
              title: chosen.mod.archive
                ? 'Open its installer again'
                : 'The library has no archive of it',
              disabled: !api || !chosen.mod.archive,
              go: () => void reinstall([menu.id]),
            },
            ...(problems
              ? [
                  {
                    label: 'Does not work with',
                    title: 'Choose mods that should not be active together with it',
                    go: () => setClashing(chosen.mod),
                  },
                ]
              : []),
            null,
            {
              label: 'New section above',
              title: free ? 'Only in the mod order, without a search' : undefined,
              disabled: !sections || free,
              go: () => setNaming(places.get(menu.id)!),
            },
            null,
            { label: chosen.row.enabled ? 'Disable' : 'Enable', go: () => toggle(menu.id) },
            {
              label: 'Disable all dependants',
              hint: needing.length ? String(needing.length) : undefined,
              title: needing.length
                ? 'Disable ' +
                  listed(
                    needing.map((mod) => mod.name),
                    6,
                  )
                : typeof needs === 'string'
                  ? needs
                  : needs
                    ? 'No active mod is known to need it'
                    : 'Reading',
              disabled: !needing.length,
              go: () => {
                const off = new Set(needing.map((mod) => mod.id))
                change({
                  rows: rows.map((row) =>
                    off.has(row.variantId) ? { ...row, enabled: false } : row,
                  ),
                })
                setSaid(count(off.size, 'mod') + ' disabled')
              },
            },
            {
              label: 'Remove from profile',
              title: 'It stays in the library',
              go: () => put(lines.filter(({ row }) => row?.variantId !== menu.id)),
            },
          ]}
        />
      )}
      {asked && heading && (
        <Menu
          at={asked.at}
          id="at-sectionmenu"
          label={heading.name}
          close={() => setAsked(null)}
          items={[
            { label: 'Rename', go: () => setNaming(asked.line) },
            { label: 'Open all', disabled: !all.some((s) => s.closed), go: () => flip(all, false) },
            { label: 'Close all', disabled: all.every((s) => s.closed), go: () => flip(all, true) },
            null,
            {
              label: 'Remove section',
              title: 'Its mods stay in the profile',
              go: () => put(lines.filter((_, i) => i !== asked.line)),
            },
          ]}
        />
      )}
      {naming !== null && (
        <NameSection
          old={lines[naming]?.section?.name}
          go={(name) => {
            const next = [...lines]
            const old = next[naming].section
            if (old) next[naming] = { section: { ...old, name } }
            else
              next.splice(naming, 0, { section: { name, mark: '', closed: false, before: null } })
            put(next)
          }}
          close={() => setNaming(null)}
        />
      )}
      {choosing && (
        <ModVersions
          id={choosing}
          {...{ data: shown.data, profile, nexus, assign }}
          close={() => setChoosing(null)}
        />
      )}
      {clashing && (
        <Clashes
          api={problems!}
          mod={clashing}
          variants={shown.data.variants}
          close={() => setClashing(null)}
        />
      )}
      {detailed && variants.has(detailed) && (
        <ModDetails
          {...shown}
          mod={variants.get(detailed)!}
          on={!!rows.find((row) => row.variantId === detailed)?.enabled}
          toggle={() => toggle(detailed)}
          {...{ api, problems, nexus, save }}
          close={() => setDetailed(null)}
        />
      )}
    </>
  )
}

/** Which version of a mod this profile has. */
function ModVersions({
  id,
  data,
  profile,
  nexus,
  assign,
  close,
}: Pick<Shown, 'data' | 'profile'> & {
  id: string
  nexus: Nexus
  assign: Assign
  close: () => void
}) {
  const profiles = data.profiles.map((p) => (p.id === profile.id ? profile : p))
  const mod = families(data.variants, profiles).find((mod) => mod.id === id)
  const about = useDetails(nexus.api, mod && idOf(mod.versions))
  if (!mod) return null
  const own = mod.used.get(profile.id)
  const files = Object.values(profile.policy.overrides).filter((winner) => winner === own?.id)
  return (
    <Dialog title={mod.name} className="at-prof at-versions" close={close}>
      <div className="list">
        <Versions
          {...{ mod, profile, profiles, about, nexus }}
          use={(v) => void assign([profile.id], [mod.id], v.id)}
        />
        {!nexus.api && !idOf(mod.versions) && mod.versions.length < 2 && (
          <p className="t-small muted">No other version is known.</p>
        )}
        {files.length > 0 && (
          <p className="t-small muted">
            Another version loses {count(files.length, 'file')} that it wins by your choice in
            Conflicts.
          </p>
        )}
      </div>
      <footer>
        <button className="at-btn t-strong primary done" onClick={close}>
          Done
        </button>
      </footer>
    </Dialog>
  )
}

const ModRow = memo(function ModRow({
  mod,
  on,
  i,
  line,
  plugins,
  changes,
  mark,
  note,
  newer,
  look,
  grip,
}: {
  mod: Variant
  on: boolean
  i: number
  /** Its place among all lines, headings too. */
  line: number
  plugins: string
  changes: string
  mark: string
  note: string
  newer: string | undefined
  look: string
  grip: Grip
}) {
  const names = plugins ? plugins.split('\n') : []
  const size = mod.archive ? bytes(space([mod])) : ''
  return (
    <div
      role="row"
      className={'at-mod' + (on ? '' : ' off') + look}
      data-i={line}
      data-mod={mod.modId}
    >
      <span role="cell" className="grip">
        <button
          className="at-grip"
          aria-label={'Move ' + mod.name}
          {...hint('Drag, or press Alt with ↑ or ↓')}
          {...grip}
        >
          <Icon name="grip" />
        </button>
      </span>
      <span role="cell">
        <State name={mod.name} on={on} />
      </span>
      <span role="cell" className="t-num muted">
        {i + 1}
      </span>
      <span
        role="cell"
        className="name t-strong"
        data-hint={[mod.name, made[mod.archive?.filename ?? '']].filter(Boolean).join('\n')}
      >
        {mark || note ? <span>{mod.name}</span> : mod.name}
        {mark && <i className="at-tag t-small">{mark}</i>}
        {note && <Sign name="note" text={note.length > 400 ? note.slice(0, 400) + '…' : note} />}
      </span>
      <span role="cell" className="plug t-small muted" data-hint={plugins}>
        {names.length > 0 && <span>{names[0]}</span>}
        {names.length > 1 && <i>+{names.length - 1}</i>}
      </span>
      <span role="cell" className="status">
        {changes &&
          (changes.split(' ') as Change[]).map((change) => (
            <Sign key={change} name={change} text={words[change]} />
          ))}
      </span>
      <span role="cell" className="t-small muted" data-hint={mod.category}>
        {mod.category}
      </span>
      <span role="cell" className="t-small muted" data-hint={mod.author}>
        {mod.author}
      </span>
      <span role="cell" className="t-small muted" data-hint={mod.version}>
        <Version own={mod.version} next={newer} />
      </span>
      <span role="cell" className="t-small muted" data-hint={size}>
        {size}
      </span>
    </div>
  )
})

/** The box that says whether something is on, and switches it. */
export function State({
  name,
  on,
  title,
  disabled,
  onClick,
}: {
  name: string
  on: boolean
  title?: string
  disabled?: boolean
  onClick?: () => void
}) {
  return (
    <button
      className="at-state t-small"
      role="switch"
      aria-checked={on}
      aria-label={name}
      {...hint(title)}
      disabled={disabled}
      onClick={onClick}
    >
      {on ? 'Active' : 'Disabled'}
    </button>
  )
}

/** An icon that stands for words, which show when the pointer rests on it. */
export function Sign({
  name,
  text,
  className,
}: {
  name: Parameters<typeof Icon>[0]['name']
  text: string
  className?: string
}) {
  return (
    <span role="img" className={className} aria-label={text} data-hint={text}>
      <Icon name={name} />
    </span>
  )
}
