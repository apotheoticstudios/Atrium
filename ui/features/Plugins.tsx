import { useEffect, useMemo, useRef, useState, type MouseEvent } from 'react'
import { Icon } from '../icons'
import type { Plugin, PluginLine } from '../preview'
import { Empty } from './Empty'
import { useList, type Column } from './List'
import { Sign, State, type Shown } from './Mods'
import { useSelect } from './select'
import { More, Tool } from './Toolbar'
import { hint } from './Hint'
import { list as listed } from './words'

const LOOT = 'Atrium cannot sort with LOOT yet'
const limits = [
  { name: 'Full', most: 254 },
  { name: 'Light', most: 4096 },
]

/** What keeps Skyrim from starting with this plugin. */
export function note(plugin: Plugin) {
  if (!plugin.enabled) return ''
  if (plugin.missing.length)
    return `Needs ${listed(plugin.missing)}. Enable or import the mod that has it, or disable ${plugin.name}.`
  return plugin.problem ?? ''
}

/** Turning one off also turns off all that need it. Skyrim needs the masters of all others. */
export function turned(plugins: Plugin[], names: Set<string>, on: boolean): Set<string> {
  const all = new Set<string>()
  const byName = new Map(plugins.map((p) => [p.name, p]))
  const waiting = [...names]
  for (const name of waiting) {
    const plugin = byName.get(name)
    if (!plugin || plugin.fixed || plugin.modOff || all.has(name)) continue
    all.add(name)
    if (on) waiting.push(...plugin.masters)
    else waiting.push(...plugins.filter((p) => p.masters.includes(name)).map((p) => p.name))
  }
  return all
}

type Item = { plugin: Plugin; i: number; mod: string; problem: string }
const columns: Column<Item>[] = [
  { label: 'Status', value: ({ plugin }) => (plugin.enabled ? 'Active' : 'Disabled') },
  { label: '#', name: 'Order', tip: 'Load order. Later plugins win', home: true },
  {
    label: 'Index',
    value: ({ plugin }) => (plugin.index ? parseInt(plugin.index.replace(':', ''), 16) : undefined),
  },
  { label: 'Name', find: 'Search plugins', value: ({ plugin }) => plugin.name },
  { label: 'Messages', grow: true, value: ({ problem }) => problem },
  { label: 'Mod', grow: true, value: ({ mod }) => mod },
]
const text = ({ plugin, mod }: Item) => plugin.name + ' ' + mod
type Filter = 'all' | 'errors' | 'off'
const matches: Record<Filter, (item: Item) => boolean> = {
  all: () => true,
  errors: ({ problem }) => !!problem,
  off: ({ plugin }) => !plugin.enabled,
}

export function Plugins({
  variants,
  plugins,
  report,
  at,
  go,
  save,
  refresh,
  past,
  setPast,
}: Shown & {
  /** Saves the complete order. */
  save: (lines: PluginLine[]) => void
  refresh: () => void
  /** Earlier states, for Undo. */
  past: PluginLine[][]
  setPast: (past: PluginLine[][]) => void
}) {
  const table = useRef<HTMLDivElement>(null)
  const [filter, setFilter] = useState<{ kind: Filter; names?: Set<string> }>({ kind: 'all' })
  const [copied, setCopied] = useState(false)
  const items = useMemo(
    () =>
      (plugins ?? []).map((plugin, i): Item => {
        const mod = plugin.variantId && variants.get(plugin.variantId)?.name
        return { plugin, i, mod: mod || (plugin.fixed ? 'Skyrim' : ''), problem: note(plugin) }
      }),
    [plugins, variants],
  )
  // A plugin stays in view after it changes, until a filter is pressed again.
  const { names } = filter
  const filtered = useMemo(
    () => (names ? items.filter(({ plugin }) => names.has(plugin.name)) : items),
    [items, names],
  )
  const list = useList('plugins', columns, filtered, text)
  const visible = list.shown.map(({ plugin }) => plugin.name)
  const { chosen, setPicked, pick, focus, onKeyDown, start } = useSelect(table, visible)
  const press = (kind: Filter) => {
    const next = kind === filter.kind ? 'all' : kind
    const shown = items.filter(matches[next]).map(({ plugin }) => plugin.name)
    setFilter({ kind: next, names: next === 'all' ? undefined : new Set(shown) })
    setPicked(new Set())
  }
  // Another screen asked for the plugins of a mod.
  const wanted = useRef(at)
  useEffect(() => {
    const own = wanted.current && plugins?.filter((p) => p.variantId === wanted.current)
    if (!own || !own.length) return
    wanted.current = undefined
    setPicked(new Set(own.map((p) => p.name)))
    focus(own[0].name)
  }, [plugins])

  const lines = (plugins ?? [])
    .filter((p) => !p.fixed && !p.modOff)
    .map(({ name, enabled }) => ({ name, enabled }))
  function turn(names: Set<string>, on: boolean) {
    const all = turned(plugins!, names, on)
    if (!lines.some((line) => all.has(line.name) && line.enabled !== on)) return
    setPast([...past.slice(-99), lines])
    save(lines.map((line) => (all.has(line.name) ? { ...line, enabled: on } : line)))
  }
  function undo() {
    const last = past.at(-1)
    if (!last) return
    setPast(past.slice(0, -1))
    save(last)
  }
  const undoing = useRef(undo)
  undoing.current = undo
  useEffect(() => {
    const press = (e: globalThis.KeyboardEvent) => {
      if ((e.target as Element).closest?.('input, dialog') || e.shiftKey || e.altKey) return
      if (!(e.ctrlKey || e.metaKey) || e.key.toLowerCase() !== 'z') return
      e.preventDefault()
      undoing.current()
    }
    document.addEventListener('keydown', press)
    return () => document.removeEventListener('keydown', press)
  }, [])

  if (report && !report.analysis)
    return (
      <Empty text="Atrium needs to know which mod wins before it can read the plugins.">
        <button className="at-btn t-strong primary" onClick={() => go('conflicts')}>
          Open Conflicts
        </button>
      </Empty>
    )

  const own = items.filter(({ plugin }) => chosen.has(plugin.name))
  const free = own.filter(({ plugin }) => !plugin.fixed && !plugin.modOff)
  function onClick(e: MouseEvent<HTMLElement>) {
    const target = e.target as Element
    const name = target.closest<HTMLElement>('[data-id]')?.dataset.id
    if (!name) return
    if (!target.closest('button')) return pick(name, e)
    const plugin = plugins!.find((p) => p.name === name)!
    turn(new Set([name]), !plugin.enabled)
  }

  const count = {
    errors: items.filter(matches.errors).length,
    off: items.filter(matches.off).length,
  }
  const active = [false, true].map(
    (light) => items.filter(({ plugin }) => plugin.enabled && plugin.light === light).length,
  )
  const order = items
    .filter(({ plugin }) => plugin.enabled)
    .map(({ plugin }) => `${plugin.index ?? ''}\t${plugin.name}`)
  const mods = new Set(own.map(({ plugin }) => plugin.variantId))
  return (
    <>
      <div className="at-tools" role="toolbar" aria-label="Plugins">
        <div>
          <Tool className="primary" off={LOOT}>
            <Icon name="sort" />
            Sort
          </Tool>
          <Tool off={LOOT}>
            <Icon name="off" />
            Autosort
          </Tool>
          <hr />
          <Tool off={LOOT}>Update masterlist</Tool>
          <Tool off={LOOT}>Rules</Tool>
          <Tool off={LOOT}>Groups</Tool>
          <Tool off={LOOT}>Reset rules</Tool>
          <hr />
          <Tool
            className="late2"
            off="Atrium cannot back up a load order yet. Export the plugin lists of the profile instead."
          >
            Back up
          </Tool>
          <Tool
            className="late2"
            off="Atrium cannot restore a load order yet. Import a plugin list into the profile instead."
          >
            Restore
          </Tool>
          <Tool
            className="late"
            title="Copy the load order"
            onClick={() =>
              void navigator.clipboard.writeText(order.join('\n')).then(() => {
                setCopied(true)
                setTimeout(() => setCopied(false), 2000)
              })
            }
          >
            {copied ? 'Copied' : 'Copy'}
          </Tool>
          <Tool className="late" off="Atrium does not keep a history yet">
            History
          </Tool>
          <Tool className="late" title="Read the plugins again" onClick={refresh}>
            Refresh
          </Tool>
          <More />
          <Tool
            className="end"
            title="Undo the last change (Ctrl+Z)"
            disabled={!past.length}
            onClick={undo}
          >
            Undo
          </Tool>
        </div>
        {own.length ? (
          <div>
            <Tool
              className="picked"
              title="Clear the selection (Esc)"
              onClick={() => setPicked(new Set())}
            >
              <Icon name="cross" />
              <b>{own.length}</b> selected
            </Tool>
            <hr />
            <Tool
              disabled={!free.some(({ plugin }) => !plugin.enabled)}
              onClick={() => turn(chosen, true)}
            >
              Enable
            </Tool>
            <Tool
              disabled={!free.some(({ plugin }) => plugin.enabled)}
              onClick={() => turn(chosen, false)}
            >
              Disable
            </Tool>
            <Tool off="Atrium cannot rename plugins yet. Disable it instead.">Ghost</Tool>
            <Tool off="Atrium cannot change plugins yet">Mark as light</Tool>
            <hr />
            <Tool off={LOOT}>Lock position</Tool>
            <Tool className="late2" off={LOOT}>
              Set group
            </Tool>
            <Tool className="late2" off={LOOT}>
              Add rule
            </Tool>
            <Tool
              className="late"
              title="Find the mod on Mods"
              disabled={mods.size !== 1 || mods.has(null)}
              onClick={() => go('mods', variants.get([...mods][0]!)?.modId)}
            >
              Show mod
            </Tool>
            <More />
          </div>
        ) : (
          <div>
            <Tool pressed={filter.kind === 'all'} onClick={() => press('all')}>
              All<b>{items.length.toLocaleString('en-US')}</b>
            </Tool>
            {(count.errors > 0 || filter.kind === 'errors') && (
              <Tool
                title="Plugins that keep the game from starting"
                label={`Errors, ${count.errors}`}
                pressed={filter.kind === 'errors'}
                onClick={() => press('errors')}
              >
                <span className="blocked">
                  <Icon name="cross" />
                </span>
                <b>{count.errors}</b>
              </Tool>
            )}
            {(count.off > 0 || filter.kind === 'off') && (
              <Tool pressed={filter.kind === 'off'} onClick={() => press('off')}>
                Disabled<b>{count.off}</b>
              </Tool>
            )}
          </div>
        )}
        {limits.map(({ name, most }, i) => {
          const n = active[i]
          const state = n >= most ? 'blocked' : n >= most * 0.95 ? 'warning' : ''
          const kind = name.toLowerCase()
          return (
            <span
              key={name}
              className={'at-meter t-small ' + state}
              role="meter"
              aria-label={`Active ${kind} plugins`}
              aria-valuemin={0}
              aria-valuemax={most}
              aria-valuenow={n}
              {...hint(`${n} of ${most} ${kind} plugins active`)}
            >
              <span>{name}</span>
              <i>
                <i style={{ width: Math.min(100, (n / most) * 100) + '%' }} />
              </i>
              <b>
                {n}
                <span>/{most}</span>
              </b>
            </span>
          )
        })}
      </div>
      <div
        ref={table}
        role="grid"
        aria-label="Plugin load order"
        aria-multiselectable
        aria-busy={!plugins}
        className="at-sheet table at-mods at-plugins"
        style={list.style}
        onClick={onClick}
        onKeyDown={onKeyDown}
      >
        {list.head}
        {list.shown.map(({ plugin, i, mod, problem }) => {
          const { name, enabled, fixed, modOff } = plugin
          const also =
            fixed || modOff
              ? []
              : [...turned(plugins!, new Set([name]), !enabled)].filter(
                  (other) =>
                    other !== name && plugins!.find((p) => p.name === other)!.enabled === enabled,
                )
          return (
            <div
              key={name}
              role="row"
              className={'at-mod' + (enabled ? '' : ' off')}
              aria-selected={chosen.has(name)}
              tabIndex={name === start ? 0 : -1}
              data-id={name}
            >
              <span role="gridcell">
                <State
                  name={name}
                  on={enabled}
                  disabled={fixed || modOff}
                  title={
                    fixed
                      ? 'Part of the game, always active'
                      : modOff
                        ? `Enable ${mod} in Mods to use this plugin`
                        : also.length
                          ? `Also turns ${enabled ? 'off' : 'on'} ${also.join(', ')}`
                          : undefined
                  }
                />
              </span>
              <span role="gridcell" className="t-num muted">
                {i + 1}
              </span>
              <span role="gridcell" className="t-num muted">
                {plugin.index}
              </span>
              <span role="gridcell" className="name t-strong" data-hint={name}>
                {name}
              </span>
              <span role="gridcell" className="status t-small">
                {problem && <Sign name="cross" className="cross" text={problem} />}
              </span>
              <span role="gridcell" className="t-small muted" data-hint={mod}>
                {mod}
              </span>
            </div>
          )
        })}
        {plugins && !list.shown.length && <p className="at-none t-small">No plugins match.</p>}
      </div>
    </>
  )
}
