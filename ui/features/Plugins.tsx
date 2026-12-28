import { memo, useCallback, useEffect, useMemo, useRef, useState, type MouseEvent } from 'react'
import { Icon } from '../icons'
import type { Advice } from '../loot'
import type { Plugin, PluginLine } from '../preview'
import type { Desk } from '../requests'
import type { Target, Workspace } from '../types'
import { Menu, type Item as MenuItem, type MenuAt } from './Dialog'
import { Empty } from './Empty'
import { failure } from './failure'
import { useList, type Column } from './List'
import { plain, type Loot } from './loot'
import { Sign, State, type Shown } from './Mods'
import type { Nexus } from './nexus'
import type { Note } from './Notice'
import { BackUp, Restore } from './Restore'
import { Messages, ResetRules, Rules } from './Rules'
import { useSelect } from './select'
import { below, More, Tool } from './Toolbar'
import { hint } from './Hint'
import { count as counted, list as listed } from './words'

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
export function turner(plugins: Plugin[]) {
  const byName = new Map(plugins.map((p) => [p.name, p]))
  const needing = new Map(plugins.map((p) => [p.name, [] as string[]]))
  for (const { name, masters } of plugins)
    for (const master of masters) needing.get(master)?.push(name)
  return (names: Iterable<string>, on: boolean) => {
    const all = new Set<string>()
    const waiting = [...names]
    for (const name of waiting) {
      const plugin = byName.get(name)
      if (!plugin || plugin.fixed || plugin.modOff || all.has(name)) continue
      all.add(name)
      waiting.push(...(on ? plugin.masters : (needing.get(name) ?? [])))
    }
    return all
  }
}

type Item = {
  plugin: Plugin
  i: number
  mod: string
  /** What pressing it turns on or off as well. */
  also: string | undefined
  problem: string
  /** What LOOT warns of. */
  warning: string
  /** Where it goes in the order that waits. */
  moves: string
  advice: Advice | undefined
}
const columns: Column<Item>[] = [
  { label: 'Status', value: ({ plugin }) => (plugin.enabled ? 'Active' : 'Disabled') },
  { label: '#', name: 'Order', tip: 'Load order. Later plugins win', home: true },
  {
    label: 'Index',
    value: ({ plugin }) => (plugin.index ? parseInt(plugin.index.replace(':', ''), 16) : undefined),
  },
  { label: 'Name', find: 'Search plugins', value: ({ plugin }) => plugin.name },
  {
    label: 'Messages',
    grow: true,
    value: ({ moves, problem, warning }) => moves || problem || warning,
  },
  { label: 'Group', grow: true, value: ({ advice }) => advice?.group },
  { label: 'Mod', grow: true, value: ({ mod }) => mod },
]
const text = ({ plugin, mod }: Item) => plugin.name + ' ' + mod
type Filter = 'all' | 'warnings' | 'errors' | 'off' | 'rules' | 'moves'
const matches: Record<Filter, (item: Item) => boolean> = {
  all: () => true,
  warnings: ({ warning }) => !!warning,
  errors: ({ problem }) => !!problem,
  off: ({ plugin }) => !plugin.enabled,
  rules: ({ advice }) => !!advice?.rule,
  moves: ({ moves }) => !!moves,
}

export function Plugins({
  profile,
  variants,
  plugins,
  report,
  at,
  go,
  save,
  refresh,
  past,
  setPast,
  loot,
  nexus,
  desk,
  saveProfile,
  load,
  tell,
}: Shown & {
  /** Saves the complete order. */
  save: (lines: PluginLine[]) => void
  refresh: () => void
  /** Earlier states, for Undo. */
  past: PluginLine[][]
  setPast: (past: PluginLine[][]) => void
  loot: Loot
  nexus: Nexus
  desk: Desk | undefined
  /** Saves the profile and says which one that is. */
  saveProfile: () => Promise<Target>
  load: (workspace: Workspace) => void
  tell: (note: Note) => void
}) {
  const table = useRef<HTMLDivElement>(null)
  const [filter, setFilter] = useState<{ kind: Filter; group?: string; names?: Set<string> }>({
    kind: 'all',
  })
  /** The tool that did its work a moment ago, and what it says then. */
  const [did, setDid] = useState<{ tool: string; text: string }>()
  const say = (tool: string, text: string) => {
    setDid({ tool, text })
    setTimeout(() => setDid((now) => (now?.tool === tool ? undefined : now)), 2000)
  }
  const label = (tool: string) => (did?.tool === tool ? did.text : tool)
  const [menu, setMenu] = useState<{ at: MenuAt; label: string; items: MenuItem[] }>()
  const closeMenu = useCallback(() => setMenu(undefined), [])
  const [dialog, setDialog] = useState<
    'rules' | 'groups' | 'reset' | 'messages' | 'backup' | 'restore'
  >()
  const close = () => setDialog(undefined)
  const { report: advised, offer } = loot
  const turned = useMemo(() => turner(plugins ?? []), [plugins])
  const items = useMemo(() => {
    const enabled = new Map(plugins?.map((plugin) => [plugin.name, plugin.enabled]))
    const byName = new Map(advised?.plugins.map((advice) => [advice.name, advice]))
    const places = new Map(plugins?.map((plugin, i) => [plugin.name, i + 1]))
    return (offer?.plugins ?? plugins ?? []).map((plugin, i): Item => {
      const mod = plugin.variantId && variants.get(plugin.variantId)?.name
      const advice = byName.get(plugin.name)
      const { name } = plugin
      const also = [...turned([name], !plugin.enabled)].filter(
        (other) => other !== name && enabled.get(other) === plugin.enabled,
      )
      const serious = plugin.enabled ? advice?.messages.filter((m) => m.level !== 'say') : []
      return {
        plugin,
        i,
        mod: mod || (plugin.fixed ? 'Skyrim' : ''),
        also: also.length ? listed(also, 12) : undefined,
        problem: note(plugin),
        warning: serious?.map((message) => plain(message.text)).join('\n') ?? '',
        moves: offer?.moves.has(plugin.name)
          ? `Moves from ${places.get(plugin.name)} to ${i + 1}`
          : '',
        advice,
      }
    })
  }, [plugins, variants, advised, offer, turned])
  // A plugin stays in view after it changes, until a filter is pressed again.
  const { names } = filter
  const filtered = useMemo(
    () => (names ? items.filter(({ plugin }) => names.has(plugin.name)) : items),
    [items, names],
  )
  const list = useList('plugins', columns, filtered, text)
  const visible = list.shown.map(({ plugin }) => plugin.name)
  const { chosen, setPicked, pick, focus, onKeyDown, start } = useSelect(table, visible)
  const filterBy = (wanted: (item: Item) => boolean, kind: Filter, group?: string) => {
    const shown = items.filter(wanted).map(({ plugin }) => plugin.name)
    setFilter(kind === 'all' && !group ? { kind } : { kind, group, names: new Set(shown) })
    setPicked(new Set())
  }
  const press = (kind: Filter) => {
    const next = kind === filter.kind && !filter.group ? 'all' : kind
    filterBy(matches[next], next)
  }
  // What moves is only of interest while an order waits.
  useEffect(() => {
    if (!offer) setFilter((filter) => (filter.kind === 'moves' ? { kind: 'all' } : filter))
  }, [offer])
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
    const all = turned(names, on)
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

  function apply() {
    setPast([...past.slice(-99), lines])
    const known = new Set(lines.map((line) => line.name))
    save(
      offer!.plugins
        .filter((plugin) => known.has(plugin.name))
        .map(({ name, enabled }) => ({ name, enabled })),
    )
    loot.applied()
  }
  const failed = (title: string) => (err: unknown) =>
    tell({ kind: 'cross', title, text: failure(err).message })
  /** Puts the chosen plugins into a group, or lets LOOT decide again. */
  async function regroup(group: string | null) {
    // shortcut: LOOT looks at everything again after each one, until the backend takes several.
    for (const { plugin, advice } of free) {
      const after = advice?.rule?.after ?? []
      if (group || advice?.rule?.group)
        await loot.change({ type: 'rule', plugin: plugin.name, group, after })
    }
  }

  const count = {
    warnings: items.filter(matches.warnings).length,
    rules: items.filter(matches.rules).length,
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
  const sorting = loot.asked && loot.waits && !loot.off
  const trouble = loot.off ? undefined : (loot.failed?.message ?? loot.problem)
  const said = advised
    ? advised.plugins.reduce((n, p) => n + p.messages.length, advised.messages.length)
    : 0
  const undoer = (
    <Tool
      className="end"
      title="Undo the last change (Ctrl+Z)"
      disabled={!past.length}
      onClick={undo}
    >
      Undo
    </Tool>
  )
  return (
    <>
      <div className="at-tools" role="toolbar" aria-label="Plugins">
        {offer ? (
          <div>
            <Tool className="primary" title="Save this load order" onClick={apply}>
              Apply sorted order
            </Tool>
            <Tool
              title="Show only the plugins that move"
              pressed={filter.kind === 'moves'}
              onClick={() => press('moves')}
            >
              {counted(offer.moves.size, 'plugin')} {offer.moves.size === 1 ? 'moves' : 'move'}
            </Tool>
            <Tool title="Keep the order as it was" onClick={loot.discard}>
              Discard
            </Tool>
            {undoer}
          </div>
        ) : (
          <div>
            <Tool
              className={loot.done || sorting ? '' : 'primary'}
              title="Work out the load order with LOOT. Nothing changes until you apply it"
              off={loot.off}
              disabled={sorting}
              onClick={loot.sort}
            >
              <Icon name={loot.done && !loot.off ? 'check' : 'sort'} />
              {sorting ? 'Sorting' : loot.done && !loot.off ? 'Sorted' : 'Sort'}
            </Tool>
            <Tool
              title="Sort whenever plugins change"
              off={loot.off}
              pressed={loot.auto}
              onClick={() => loot.setAuto(!loot.auto)}
            >
              <Icon name={loot.auto ? 'on' : 'off'} />
              Autosort
            </Tool>
            <hr />
            <Tool
              title={
                advised &&
                `Masterlist from ${new Date(advised.updated).toLocaleDateString('en-GB', { day: 'numeric', month: 'long', year: 'numeric' })}`
              }
              off={loot.off}
              disabled={loot.busy}
              onClick={() =>
                void loot
                  .update()
                  .then(
                    (changed) => say('Update masterlist', changed ? 'Updated' : 'Up to date'),
                    failed('Can’t update the masterlist'),
                  )
              }
            >
              {label('Update masterlist')}
            </Tool>
            <Tool
              title="Manage plugin rules"
              off={loot.off}
              disabled={!advised}
              onClick={() => setDialog('rules')}
            >
              Rules
            </Tool>
            <Tool
              title="Manage plugin groups"
              off={loot.off}
              disabled={!advised}
              onClick={() => setDialog('groups')}
            >
              Groups
            </Tool>
            <Tool
              title="Remove all custom rules"
              off={loot.off}
              disabled={
                loot.failed?.code !== 'USERLIST' && !advised?.ownGroups.length && !count.rules
              }
              onClick={() => setDialog('reset')}
            >
              Reset rules
            </Tool>
            <hr />
            <Tool
              className="late2"
              title="Give the present state of this profile a name"
              disabled={!desk}
              onClick={() => setDialog('backup')}
            >
              {label('Back up')}
            </Tool>
            <Tool
              className="late2"
              title="Bring back the mods, rules and load order of another time"
              disabled={!desk}
              onClick={() => setDialog('restore')}
            >
              Restore
            </Tool>
            <Tool
              className="late"
              title="Copy the load order"
              onClick={() =>
                void navigator.clipboard
                  .writeText(order.join('\n'))
                  .then(() => say('Copy', 'Copied'))
              }
            >
              {label('Copy')}
            </Tool>
            <Tool
              className="late"
              title="Earlier changes of this profile"
              off={desk ? undefined : 'Open the desktop app to see the history'}
              onClick={() => go('history', 'Profiles')}
            >
              History
            </Tool>
            <Tool className="late" title="Read the plugins again" onClick={refresh}>
              Refresh
            </Tool>
            <More />
            {undoer}
            {trouble && (
              <p className="at-fail t-small" role="alert">
                <Icon name="cross" />
                {trouble}
              </p>
            )}
          </div>
        )}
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
            <Tool off="Atrium cannot lock a plugin yet. Add a rule instead.">Lock position</Tool>
            <Tool
              className="late2"
              off={loot.off}
              disabled={!advised || !free.length || loot.busy}
              onClick={(e) => {
                const groups = new Set(free.map(({ advice }) => advice?.rule?.group ?? null))
                const item = (label: string, group: string | null) => ({
                  label,
                  checked: groups.size === 1 && groups.has(group),
                  go: () => void regroup(group).catch(failed('Can’t set the group')),
                })
                const items = advised!.groups.map(({ name }) => item(name, name))
                setMenu({
                  at: below(e),
                  label: 'Group',
                  items: [item('Decided by LOOT', null), ...items],
                })
              }}
            >
              Set group
            </Tool>
            <Tool
              className="late2"
              title={own.length === 1 ? undefined : 'Select one plugin for this'}
              off={loot.off}
              disabled={!advised || free.length !== 1 || own.length !== 1}
              onClick={() => setDialog('rules')}
            >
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
            <Tool
              pressed={filter.kind === 'all' && !filter.group}
              onClick={() => filterBy(matches.all, 'all')}
            >
              All<b>{items.length.toLocaleString('en-US')}</b>
            </Tool>
            {(count.warnings > 0 || filter.kind === 'warnings') && (
              <Tool
                title="Plugins that LOOT warns of"
                label={`Warnings, ${count.warnings}`}
                pressed={filter.kind === 'warnings'}
                onClick={() => press('warnings')}
              >
                <span className="warning">
                  <Icon name="warning" />
                </span>
                <b>{count.warnings}</b>
              </Tool>
            )}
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
            {(count.rules > 0 || filter.kind === 'rules') && (
              <Tool pressed={filter.kind === 'rules'} onClick={() => press('rules')}>
                With rules<b>{count.rules}</b>
              </Tool>
            )}
            {advised && (
              <Tool
                title="Show one group"
                pressed={!!filter.group}
                onClick={(e) => {
                  if (filter.group) return filterBy(matches.all, 'all')
                  const used = new Set(items.flatMap(({ advice }) => advice?.group ?? []))
                  const names = advised.groups.map(({ name }) => name).filter((n) => used.has(n))
                  setMenu({
                    at: below(e),
                    label: 'Group',
                    items: names.map((group) => ({
                      label: group,
                      go: () => filterBy(({ advice }) => advice?.group === group, 'all', group),
                    })),
                  })
                }}
              >
                {filter.group ?? 'Group'}
              </Tool>
            )}
            {said > 0 && (
              <Tool title="Everything that LOOT says" onClick={() => setDialog('messages')}>
                Messages<b>{said.toLocaleString('en-US')}</b>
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
        {list.shown.map((item) => (
          <Line
            key={item.plugin.name}
            item={item}
            chosen={chosen.has(item.plugin.name)}
            start={item.plugin.name === start}
          />
        ))}
        {plugins && !list.shown.length && <p className="at-none t-small">No plugins match.</p>}
      </div>
      <span className="sr" role="status">
        {sorting ? 'Sorting' : loot.done && loot.asked ? 'Sorted' : ''}
      </span>
      {menu && <Menu {...menu} close={closeMenu} />}
      {advised && (dialog === 'rules' || dialog === 'groups') && (
        <Rules
          kind={dialog}
          {...{ loot, close }}
          report={advised}
          start={dialog === 'rules' && own.length === 1 ? own[0].plugin.name : ''}
        />
      )}
      {dialog === 'reset' && <ResetRules {...{ loot, close }} report={advised} />}
      {dialog === 'messages' && advised && <Messages {...{ nexus, close }} report={advised} />}
      {dialog === 'backup' && desk && (
        <BackUp
          {...{ desk, profile }}
          save={saveProfile}
          close={(done) => {
            close()
            if (done) say('Back up', 'Backed up')
          }}
        />
      )}
      {dialog === 'restore' && desk && (
        <Restore {...{ desk, profile, load, tell, close }} save={saveProfile} />
      )}
    </>
  )
}

/** Drawn again only if something about it changed, because there can be thousands. */
const Line = memo(function Line({
  item: { plugin, i, mod, also, problem, warning, moves, advice },
  chosen,
  start,
}: {
  item: Item
  chosen: boolean
  /** Tab goes to this one. */
  start: boolean
}) {
  const { name, enabled, fixed, modOff } = plugin
  return (
    <div
      role="row"
      className={'at-mod' + (enabled ? '' : ' off')}
      aria-selected={chosen}
      tabIndex={start ? 0 : -1}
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
                : also && `Also turns ${enabled ? 'off' : 'on'} ${also}`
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
        {moves && <Sign name="moved" text={moves} />}
        {problem && <Sign name="cross" className="cross" text={problem} />}
        {warning && <Sign name="warning" className="warning" text={warning} />}
      </span>
      <span role="gridcell" className="t-small muted" data-hint={advice?.group}>
        {advice?.group}
      </span>
      <span role="gridcell" className="t-small muted" data-hint={mod}>
        {mod}
      </span>
    </div>
  )
})
