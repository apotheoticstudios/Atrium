import {
  memo,
  useCallback,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type KeyboardEvent,
  type MouseEvent,
} from 'react'
import { Arrow, Icon, type IconName } from '../icons'
import { useKept } from '../kept'
import type { Tool as Program } from '../launcher'
import type { Level, Need, Problem, Sources } from '../problems'
import type { Desk } from '../requests'
import type { Target, Variant } from '../types'
import { turnedOn } from './changes'
import { CheckEvery, CheckGame } from './CheckFiles'
import { Menu, type Item as MenuItem, type MenuAt } from './Dialog'
import { Empty } from './Empty'
import { failure } from './failure'
import { FindMod } from './FindMod'
import type { Health } from './health'
import { useList, type Column } from './List'
import { Sign, type Shown } from './Mods'
import { Names, type Note } from './Notice'
import { hint } from './Hint'
import { below, More, Tool } from './Toolbar'
import { list as listed } from './words'

const levels: Record<Level, { icon: IconName; name: string; many: string; color: string }> = {
  blocked: {
    icon: 'cross',
    name: 'Stops Skyrim',
    many: 'Problems that stop Skyrim',
    color: 'blocked',
  },
  warning: { icon: 'warning', name: 'Warning', many: 'Warnings', color: 'warning' },
  hint: { icon: 'suggested', name: 'Hint', many: 'Hints', color: 'muted' },
}
const order = Object.keys(levels) as Level[]
type Filter = 'all' | 'hidden' | Level

const kinds = ['Setup', 'Crashes', 'Requirements', 'Plugins', 'Mods', 'Tools'] as const
type Kind = (typeof kinds)[number]
const OUTDATED = 'OUTDATED_OUTPUT:'
const SKYHUD = 'SKYHUD_PRESET'
const PLUGIN = /\.es[mpl]$/i
const kindByKey: Partial<Record<string, Kind>> = {
  'Game folder': 'Setup',
  Runtime: 'Setup',
  SKSE: 'Setup',
  Profile: 'Setup',
  Deployment: 'Setup',
  Recovery: 'Setup',
  PROGRAM_FILES: 'Setup',
  ONEDRIVE: 'Setup',
  NO_CRASH_LOGGER: 'Crashes',
  skse_missing: 'Requirements',
  skse_scripts: 'Requirements',
  address_library: 'Requirements',
  plugin_old: 'Plugins',
  plugin_newer: 'Plugins',
  Plugins: 'Plugins',
  NEEDS_BEHAVIOUR: 'Tools',
}
/** The heading that a problem is under. Most are about the files of a mod. */
function kindOf({ key, title, need }: Problem): Kind {
  if (need) return 'Requirements'
  if (key.startsWith('LAST_RUN:')) return 'Crashes'
  if (key.startsWith(OUTDATED)) return 'Tools'
  return kindByKey[key] ?? (PLUGIN.test(title) ? 'Plugins' : 'Mods')
}

type Item = { id: string; problem: Problem; kind: Kind }
const columns: Column<Item>[] = [
  { label: '', name: 'Kind' },
  { label: 'Problem', find: 'Search problems', value: ({ problem }) => problem.title },
  { label: '', name: 'Actions' },
]
const text = ({ problem }: Item) => [problem.title, problem.text, ...problem.files].join('\n')
/** What the arrow keys go through. */
const ROW = '.at-mod, .at-kind'
/** Tools that make the animations of mods work. */
const BEHAVIOUR = ['pandora', 'nemesis', 'fnis']

/** What the button of a problem does. */
type Way = {
  label: string
  title?: string
  /** Why it cannot be used now. */
  off?: string
  /** It changes the profile, so a new check follows. */
  changes?: boolean
  go: (button: HTMLElement) => void
}

export function Problems({
  health,
  sources,
  tools,
  running,
  run,
  deploy,
  reinstall,
  undo,
  tell,
  desk,
  reaches,
  searching,
  save,
  refresh,
  ...shown
}: Shown & {
  health: Health
  sources: () => Promise<Sources>
  tools: Program[]
  /** The tools that are starting. */
  running: string[]
  run: (tool: string) => void
  deploy: { off?: string; go: () => void; recover: () => void }
  /** Opens the stored ZIPs of these versions. */
  reinstall: (ids: string[]) => Promise<void>
  undo: (() => void) | undefined
  tell: (note: Note) => void
  desk: Desk | undefined
  /** Whether a deploy goes to Skyrim itself. */
  reaches: boolean
  /** A search for a broken mod is not over yet. */
  searching: boolean
  save: () => Promise<Target>
  refresh: () => Promise<unknown>
}) {
  const { problems, failed, checking, learning } = health
  const { profile, variants, plugins, go } = shown
  const latest = useRef(shown)
  latest.current = shown
  const table = useRef<HTMLDivElement>(null)
  const [wanted, setFilter] = useState<Filter>('all')
  const [menu, setMenu] = useState<{ at: MenuAt; label: string; items: MenuItem[] } | null>(null)
  const [dialog, setDialog] = useState<'find' | 'every' | 'game'>()
  const [listing, setListing] = useState<{ title: string; names: string[]; mono: boolean }>()
  /** Rows whose button was pressed, until the next check says whether that helped. */
  const [waiting, setWaiting] = useState<Set<string>>(new Set())
  useEffect(() => setWaiting(new Set()), [problems])

  const all = useMemo(() => {
    const seen = new Map<string, number>()
    return (problems ?? []).map((problem): Item => {
      // Several files can have the same thing wrong with them.
      const own = [problem.key, problem.title, problem.text].join('\n')
      const n = seen.get(own) ?? 0
      seen.set(own, n + 1)
      return { id: own + '\n' + n, problem, kind: kindOf(problem) }
    })
  }, [problems])
  const matches = (filter: Filter) => (item: Item) => {
    const { silenced, level } = item.problem
    return filter === 'hidden' ? silenced : !silenced && (filter === 'all' || filter === level)
  }
  const number = (filter: Filter) => all.filter(matches(filter)).length
  // The last one of a filter can be gone.
  const filter = number(wanted) ? wanted : 'all'
  const items = useMemo(() => all.filter(matches(filter)), [all, filter])
  const list = useList('problems', columns, items, text)
  const [closed, setClosed] = useKept<Kind[]>('problems.closed', [])
  // The groups with the worst problems come first.
  const groups = useMemo(() => {
    const found = kinds.map((kind) => {
      const items = list.shown.filter((item) => item.kind === kind)
      const worst = order.findIndex((level) => items.some((item) => item.problem.level === level))
      return { kind, items, worst }
    })
    return found.filter(({ items }) => items.length).sort((a, b) => a.worst - b.worst)
  }, [list.shown])
  // A search shows what it finds.
  const isOpen = (kind: Kind) => !!list.query || !closed.includes(kind)

  // Only one row is in the way of Tab, and the arrow keys go to the others.
  const [here, setHere] = useState<string>()
  function fold(kind: Kind) {
    if (list.query) return
    const rest = closed.filter((other) => other !== kind)
    setClosed(rest.length < closed.length ? rest : [...closed, kind])
  }
  const ids = groups.flatMap(({ kind, items }) => [
    kind,
    ...(isOpen(kind) ? items.map((item) => item.id) : []),
  ])
  const start = here && ids.includes(here) ? here : ids[0]
  const place = useRef<number>(undefined)
  const rows = () => [...(table.current?.querySelectorAll<HTMLElement>(ROW) ?? [])]
  // The row that had the focus can be gone, and then the next one gets it.
  useLayoutEffect(() => {
    if (place.current === undefined || document.activeElement !== document.body) return
    const left = rows()
    left[Math.min(place.current, left.length - 1)]?.focus({ preventScroll: true })
  }, [list.shown])
  function keys(e: KeyboardEvent<HTMLElement>) {
    const every = rows()
    const at = every.indexOf((e.target as Element).closest<HTMLElement>(ROW)!)
    const to = { ArrowDown: at + 1, ArrowUp: at - 1, Home: 0, End: every.length - 1 }[e.key]
    if (at < 0 || to === undefined) return
    e.preventDefault()
    every[to]?.focus()
  }

  /** Turns on what a mod needs, in the version that the profile has or else in the newest. */
  function turnOn(modId: string, own: Variant[]) {
    const { profile, variants, change } = latest.current
    const fits = own.filter((v) => v.modId === modId).map((v) => v.id)
    change({ rows: turnedOn(profile.rows, fits, variants) })
  }
  async function enable({ modId, nexusMod }: Need, id: string, anchor: HTMLElement) {
    try {
      const pages = modId ? [] : ((await sources()) ?? [])
      const ids = new Set(pages.filter((s) => s.modId === nexusMod).map((s) => s.variantId))
      const own = latest.current.data.variants.filter((v) => v.modId === modId || ids.has(v.id))
      const names = new Map(own.map((v) => [v.modId, v.name]))
      const [first] = names.keys()
      if (names.size === 1) return turnOn(first, own)
      if (!names.size) throw { message: 'The library changed. Check again.' }
      // One page can have several mods, and only the person knows which one is meant.
      setMenu({
        at: { anchor },
        label: 'Enable',
        items: [...names].map(([modId, label]) => ({
          label,
          go: () => {
            setWaiting((all) => new Set(all).add(id))
            turnOn(modId, own)
          },
        })),
      })
    } catch (err) {
      tell({ kind: 'cross', title: 'Can’t enable this', text: failure(err).message })
    }
    setWaiting((all) => new Set([...all].filter((other) => other !== id)))
  }
  function wayOf({ id, problem }: Item): Way | undefined {
    const { key, title, level, fix, mods, need } = problem
    if (need) {
      const { nexusMod } = need
      if (fix === 'enable')
        return { label: 'Enable', changes: true, go: (button) => void enable(need, id, button) }
      if (nexusMod) return { label: 'Show in Browse', go: () => go('browse', String(nexusMod)) }
      // It left the library, so the mod that needs it has to say something else.
      return { label: 'Show in Mods', go: () => go('mods', variants.get(mods[0])?.modId) }
    }
    if (fix === 'disable') {
      const off = new Set(mods)
      return {
        label: 'Disable',
        changes: true,
        title: 'Turns off ' + listed(names(mods), 12),
        go: () =>
          shown.change({
            rows: profile.rows.map((row) =>
              off.has(row.variantId) ? { ...row, enabled: false } : row,
            ),
          }),
      }
    }
    // The library cannot offer the presets, so this is its page on Nexus Mods.
    if (key === SKYHUD && !fix) return { label: 'Show in Browse', go: () => go('browse', '463') }
    if (fix === 'reinstall')
      return {
        label: key === SKYHUD ? 'Choose a preset' : 'Reinstall',
        title: 'Install the stored file again with other choices',
        go: () => void reinstall(mods),
      }
    if (fix === 'deploy') return { label: 'Deploy', off: deploy.off, go: deploy.go }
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
    if (key === 'Recovery') return { label: 'Recover', go: deploy.recover }
    if (key === 'Game folder') return { label: 'Open Settings', go: () => go('settings') }
    if (level === 'blocked' && PLUGIN.test(title)) {
      const own = plugins?.find((plugin) => plugin.name === title)?.variantId
      return { label: 'Show in Plugins', go: () => go('plugins', own ?? undefined) }
    }
  }
  const names = (ids: string[]) => ids.map((id) => variants.get(id)?.name ?? id)

  function press(e: MouseEvent<HTMLElement>) {
    const button = (e.target as Element).closest<HTMLElement>('button[data-do]')
    const id = button?.closest<HTMLElement>('.at-mod')?.dataset.id
    const item = list.shown.find((item) => item.id === id)
    if (!button || !item) return
    const { problem } = item
    if (button.dataset.do === 'hide') void health.silence(problem, !problem.silenced)
    else if (button.dataset.do === 'list') {
      const mono = problem.files.length > 0
      setListing({ title: problem.title, names: mono ? problem.files : names(problem.mods), mono })
    } else {
      const way = wayOf(item)!
      if (way.changes) setWaiting((all) => new Set(all).add(item.id))
      way.go(button)
    }
  }
  const closeMenu = useCallback(() => setMenu(null), [])

  if (failed && !checking)
    return failed.code === 'RULE_CYCLE' ? (
      <Empty text="The winners you picked go round in a circle.">
        <button className="at-btn t-strong primary" onClick={() => go('conflicts')}>
          Open Conflicts
        </button>
      </Empty>
    ) : (
      <Empty text={failed.message}>
        <button className="at-btn t-strong primary" onClick={health.again}>
          Try again
        </button>
      </Empty>
    )
  if (!problems)
    return (
      <Empty
        text={
          health.held
            ? 'The first check starts as soon as Atrium is done with the rest.'
            : 'Checking every file of this profile. The first time can take minutes.'
        }
      />
    )

  const line = (item: Item) => {
    const way = wayOf(item)
    const { files, mods } = item.problem
    return (
      <Line
        key={item.id}
        item={item}
        label={way?.label}
        title={way?.off ?? way?.title}
        off={!!way?.off || waiting.has(item.id)}
        // The text names the first ones.
        more={files.length > 3 || (!files.length && mods.length > 5)}
        start={item.id === start}
      />
    )
  }
  const percent = learning?.total ? Math.floor((learning.done / learning.total) * 100) : 0
  return (
    <>
      <div className="at-tools at-logbar" role="toolbar" aria-label="Problems">
        <div>
          <Tool pressed={filter === 'all'} onClick={() => setFilter('all')}>
            All<b>{number('all').toLocaleString('en-US')}</b>
          </Tool>
          {order
            .filter((level) => number(level) > 0)
            .map((level) => (
              <Tool
                key={level}
                title={levels[level].many}
                label={`${levels[level].many}, ${number(level)}`}
                pressed={filter === level}
                onClick={() => setFilter(filter === level ? 'all' : level)}
              >
                <span className={levels[level].color}>
                  <Icon name={levels[level].icon} />
                </span>
                <b>{number(level).toLocaleString('en-US')}</b>
              </Tool>
            ))}
          {number('hidden') > 0 && (
            <Tool
              pressed={filter === 'hidden'}
              onClick={() => setFilter(filter === 'hidden' ? 'all' : 'hidden')}
            >
              Hidden<b>{number('hidden').toLocaleString('en-US')}</b>
            </Tool>
          )}
        </div>
        <div>
          <Tool
            className="late"
            title="Turns off half of the mods until one is left"
            off={
              searching
                ? 'End the other search first'
                : profile.rows.filter((row) => row.enabled).length < 2
                  ? 'This needs two mods that are on'
                  : undefined
            }
            disabled={!desk}
            onClick={() => setDialog('find')}
          >
            Find a broken mod
          </Tool>
          <Tool
            className="late"
            title="Reads every file, so Atrium only does it when you ask"
            disabled={!desk}
            onClick={(e) =>
              setMenu({
                at: below(e),
                label: 'Check files',
                items: [
                  { label: 'Library and last deploy', go: () => setDialog('every') },
                  { label: 'Folder of Skyrim', go: () => setDialog('game') },
                ],
              })
            }
          >
            Check files
          </Tool>
          <More />
          {learning ? (
            <Tool
              title={learning.stopping ? 'Atrium waits for the last answer' : 'Press to stop'}
              disabled={learning.stopping}
              onClick={health.stop}
            >
              Asking Nexus Mods {percent}%
            </Tool>
          ) : (
            <Tool
              title="Ask Nexus Mods what the mods of this profile need"
              onClick={() => void health.learn()}
            >
              Check requirements
            </Tool>
          )}
          <Tool disabled={checking} onClick={health.again}>
            {checking ? 'Checking' : 'Check again'}
          </Tool>
          <Tool title="Undo the last change (Ctrl+Z)" disabled={!undo} onClick={undo}>
            Undo
          </Tool>
        </div>
        {health.unlearned && (
          <p className="t-small muted">
            Atrium could not check what some mods need. {health.unlearned}
          </p>
        )}
      </div>
      {!items.length ? (
        <Empty text="No problems" />
      ) : (
        <div
          ref={table}
          role="grid"
          aria-label="Problems"
          aria-busy={checking}
          className="at-sheet table at-mods at-problems"
          onClick={press}
          onKeyDown={keys}
          onFocus={(e) => {
            const row = e.target.closest<HTMLElement>(ROW)
            place.current = row ? rows().indexOf(row) : undefined
            if (row) setHere(row.dataset.id)
          }}
          onBlur={(e) => {
            if (e.relatedTarget) place.current = undefined
          }}
        >
          {list.head}
          {groups.map(({ kind, items, worst }) => (
            <div key={kind} role="rowgroup" aria-label={kind}>
              <div role="row" className="kind">
                <span role="gridcell">
                  <button
                    className="at-kind t-small"
                    data-id={kind}
                    tabIndex={kind === start ? 0 : -1}
                    aria-expanded={isOpen(kind)}
                    onClick={() => fold(kind)}
                  >
                    <Arrow />
                    <b>{kind}</b>
                    <span className="muted">{items.length.toLocaleString('en-US')}</span>
                    {!isOpen(kind) && (
                      <Sign
                        name={levels[order[worst]].icon}
                        text={levels[order[worst]].name}
                        className={levels[order[worst]].color}
                      />
                    )}
                  </button>
                </span>
              </div>
              {isOpen(kind) && items.map(line)}
            </div>
          ))}
          {!list.shown.length && <p className="at-none t-small">No problems match.</p>}
        </div>
      )}
      {menu && <Menu at={menu.at} label={menu.label} items={menu.items} close={closeMenu} />}
      {listing && <Names {...listing} close={() => setListing(undefined)} />}
      {dialog === 'find' && (
        <FindMod
          desk={desk!}
          {...{ profile, variants, reaches, save, refresh }}
          close={() => setDialog(undefined)}
        />
      )}
      {dialog === 'every' && <CheckEvery desk={desk!} close={() => setDialog(undefined)} />}
      {dialog === 'game' && <CheckGame desk={desk!} close={() => setDialog(undefined)} />}
    </>
  )
}

const Line = memo(function Line({
  item: { id, problem },
  label,
  title,
  off,
  more,
  start,
}: {
  item: Item
  /** The button that helps, if there is one. */
  label: string | undefined
  title: string | undefined
  off: boolean
  /** Whether it is about more than its text names. */
  more: boolean
  /** Tab goes to this one. */
  start: boolean
}) {
  const { level, need, silenced } = problem
  const { icon, name, color } = levels[level]
  const blocked = level === 'blocked'
  const tab = start ? 0 : -1
  return (
    <div role="row" className="at-mod" data-id={id} tabIndex={tab}>
      <span role="gridcell">
        <Sign name={icon} text={name} className={color} />
      </span>
      <span role="gridcell" className="words">
        <b className="t-strong">{problem.title}</b>
        <span className="t-small muted">
          {problem.text}
          {need?.note && ` “${need.note}”`}
        </span>
      </span>
      <span role="gridcell" className="acts">
        {more && (
          <button className="at-tool t-small" data-do="list" tabIndex={tab}>
            Show all
          </button>
        )}
        {label && (
          <button
            className="at-use t-small"
            data-do="fix"
            tabIndex={tab}
            disabled={off}
            {...hint(title)}
          >
            {label}
          </button>
        )}
        <button
          className="at-tool t-small"
          data-do="hide"
          tabIndex={tab}
          disabled={blocked}
          {...hint(blocked ? 'It stops Skyrim, so it always shows' : undefined)}
        >
          {silenced ? 'Show' : 'Hide'}
        </button>
      </span>
    </div>
  )
})
