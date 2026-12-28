import { memo, useEffect, useMemo, useRef, useState } from 'react'
import { Icon } from '../icons'
import type { Draft, Plugin, Report } from '../preview'
import type { ProblemsApi } from '../problems'
import type { LibraryApi, Profile, Row, Target, Variant, Workspace } from '../types'
import type { Change } from './changes'
import type { Conflicts } from './pairs'
import { Dialog, Menu, menuAt, type MenuAt } from './Dialog'
import { land, useDrag, type Grip } from './drag'
import { Empty } from './Empty'
import { bytes } from './format'
import { families, Next, type Assign } from './Library'
import { useList, type Column } from './List'
import { ModDetails } from './ModDetails'
import { move } from './order'
import { hint } from './Hint'
import type { Newer, Nexus } from './nexus'
import type { Page } from './Sidebar'
import { idOf, useDetails, Versions } from './Versions'
import { count } from './words'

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
  change: (next: Partial<Draft>) => void
}

type Item = { row: Row; mod: Variant; i: number; plugins: string; changes: string }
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
  { label: 'Size', grow: true, value: ({ mod }) => mod.archive?.bytes },
]
const text = ({ mod, plugins }: Item) => mod.name + ' ' + plugins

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

export function Mods({
  changes,
  api,
  problems,
  save,
  nexus,
  updates,
  offer,
  assign,
  ...shown
}: Shown & {
  changes?: Map<string, Change[]>
  api?: LibraryApi
  problems?: ProblemsApi
  save: () => Promise<Target>
  nexus: Nexus
  /** What Nexus Mods has newer, by the `modId` of the mod. */
  updates: Map<string, Newer>
  /** Asks for a ZIP to import. */
  offer: () => void
  assign: Assign
}) {
  const { profile, variants, plugins, at, go, change } = shown
  const { rows } = profile
  const table = useRef<HTMLDivElement>(null)
  const [menu, setMenu] = useState<{ at: MenuAt; id: string } | null>(null)
  const [detailed, setDetailed] = useState<string | null>(null)
  /** The mod whose versions are open. */
  const [choosing, setChoosing] = useState<string | null>(null)
  const [said, setSaid] = useState('')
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
      }
    })
  }, [rows, variants, plugins, changes])
  const list = useList('mods', columns, items, text)
  const { landing, grip } = useDrag(table, rows.length, (from, to) => {
    change({ rows: move(rows, from, to) })
    const { name } = variants.get(rows[from].variantId)!
    setSaid(`${name} moved to position ${to + 1} of ${rows.length}`)
  })
  // Another screen asked for one of the mods.
  useEffect(() => {
    const row = at && table.current?.querySelector(`[data-mod="${CSS.escape(at)}"]`)
    if (!row) return
    row.scrollIntoView?.({ block: 'center' })
    row.querySelector<HTMLElement>('.at-state')?.focus()
  }, [at])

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
  const chosen = menu && items.find(({ mod }) => mod.id === menu.id)
  const free = list.sorted || !!list.query
  return (
    <>
      <div
        ref={table}
        role="table"
        aria-label="Mod order"
        className={'at-sheet table at-mods at-modlist' + (free ? ' resorted' : '')}
        style={list.style}
        onClick={(e) => {
          const row = (e.target as Element).closest('.at-state') && rowOf(e.target)
          if (row) toggle(rows[Number(row.dataset.i)].variantId)
        }}
        onDoubleClick={(e) => {
          if ((e.target as Element).closest('button')) return
          const row = rowOf(e.target)
          if (row) setDetailed(rows[Number(row.dataset.i)].variantId)
        }}
        onContextMenu={(e) => {
          const row = rowOf(e.target)
          if (!row) return
          e.preventDefault()
          const focus = row.querySelector<HTMLElement>('.at-state')!
          setMenu({ at: menuAt(e, row, focus), id: rows[Number(row.dataset.i)].variantId })
        }}
      >
        {list.head}
        {list.shown.map(({ row, mod, i, plugins, changes }) => (
          <ModRow
            key={mod.modId}
            mod={mod}
            on={row.enabled}
            i={i}
            plugins={plugins}
            changes={changes}
            newer={updates.get(mod.modId)?.version}
            look={(menu?.id === mod.id ? ' hover' : '') + land(landing, i, rows.length)}
            grip={grip}
          />
        ))}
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
            null,
            { label: chosen.row.enabled ? 'Disable' : 'Enable', go: () => toggle(menu.id) },
            {
              label: 'Remove from profile',
              title: 'It stays in the library',
              go: () => change({ rows: rows.filter((row) => row.variantId !== menu.id) }),
            },
          ]}
        />
      )}
      {choosing && (
        <ModVersions
          id={choosing}
          {...{ data: shown.data, profile, nexus, offer, assign }}
          close={() => setChoosing(null)}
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
  offer,
  assign,
  close,
}: Pick<Shown, 'data' | 'profile'> & {
  id: string
  nexus: Nexus
  offer: () => void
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
          {...{ mod, profile, profiles, about, nexus, offer }}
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
  plugins,
  changes,
  newer,
  look,
  grip,
}: {
  mod: Variant
  on: boolean
  i: number
  plugins: string
  changes: string
  newer: string | undefined
  look: string
  grip: Grip
}) {
  const names = plugins ? plugins.split('\n') : []
  const size = mod.archive ? bytes(mod.archive.bytes) : ''
  return (
    <div
      role="row"
      className={'at-mod' + (on ? '' : ' off') + look}
      data-i={i}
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
      <span role="cell" className="name t-strong" data-hint={mod.name}>
        {mod.name}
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
        {mod.version}
        <Next version={newer} />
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
