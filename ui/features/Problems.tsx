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
  type ReactNode,
} from 'react'
import type { IconName } from '../icons'
import type { Level, Problem } from '../problems'
import type { Desk } from '../requests'
import type { Target } from '../types'
import { CheckEvery, CheckGame } from './CheckFiles'
import { Menu, type Item as MenuItem, type MenuAt } from './Dialog'
import { Download } from './Downloads'
import { Empty } from './Empty'
import { FindMod } from './FindMod'
import { LAST_RUN, OUTDATED, PLUGIN, tellSolved, type Fixes, type Way } from './fixes'
import type { Health } from './health'
import { useList, type Column } from './List'
import { Sign, type Shown } from './Mods'
import { isOpen, type Nexus } from './nexus'
import { Names } from './Notice'
import { hint } from './Hint'
import { RailLine } from './Rail'
import { More, Tool } from './Toolbar'

const levels: Record<Level, { icon: IconName; name: string; color: string }> = {
  blocked: { icon: 'cross', name: 'Stops Skyrim', color: 'blocked' },
  warning: { icon: 'warning', name: 'Warning', color: 'warning' },
  hint: { icon: 'suggested', name: 'Hint', color: 'muted' },
}
const order = Object.keys(levels)

const about = {
  Setup: 'Skyrim, SKSE and the folders of Atrium',
  Crashes: 'Runs of Skyrim that ended badly',
  Requirements: 'What mods need to work',
  Plugins: 'Plugins that Skyrim can’t load as they are',
  Mods: 'Mods with files that do not work',
  Tools: 'Tools that should run',
}
type Kind = keyof typeof about
const kinds = Object.keys(about) as Kind[]
type View = 'All' | Kind | 'Hidden'
const kindByKey: Partial<Record<string, Kind>> = {
  'Skyrim version': 'Setup',
  'Game folder': 'Setup',
  Runtime: 'Setup',
  SKSE: 'Setup',
  Profile: 'Setup',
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
/** What a problem is listed under. Most are about the files of a mod. */
function kindOf({ key, need }: Problem): Kind {
  if (need) return 'Requirements'
  if (key.startsWith(LAST_RUN)) return 'Crashes'
  if (key.startsWith(OUTDATED)) return 'Tools'
  return kindByKey[key] ?? (PLUGIN.test(key) ? 'Plugins' : 'Mods')
}

type Item = { id: string; problem: Problem; kind: Kind }
const columns: Column<Item>[] = [
  { label: '', name: 'Kind' },
  { label: 'Problem', find: 'Search problems', value: ({ problem }) => problem.title },
  { label: '', name: 'Actions' },
]
const text = ({ problem }: Item) => [problem.title, problem.text, ...problem.files].join('\n')
/** What the arrow keys go through. */
const ROW = '.at-mod'

export function Problems({
  health,
  fixes: { wayOf, together },
  nexus,
  undo,
  desk,
  reaches,
  searching,
  save,
  refresh,
  profile,
  variants,
  go,
}: Shown & {
  health: Health
  fixes: Fixes
  nexus: Nexus
  undo: (() => void) | undefined
  desk: Desk | undefined
  /** Whether a deploy goes to Skyrim itself. */
  reaches: boolean
  /** A search for a broken mod is not over yet. */
  searching: boolean
  save: () => Promise<Target>
  refresh: () => Promise<unknown>
}) {
  const { problems, failed, checking, learning } = health
  const table = useRef<HTMLDivElement>(null)
  const [wanted, setView] = useState<View>('All')
  const [menu, setMenu] = useState<{ at: MenuAt; label: string; items: MenuItem[] } | null>(null)
  const [dialog, setDialog] = useState<'find' | 'every' | 'game'>()
  const [listing, setListing] = useState<{ title: string; names: string[]; mono: boolean }>()
  /** Rows whose button was pressed, until the next check says whether that helped. */
  const [waiting, setWaiting] = useState<Set<string>>(new Set())
  useEffect(() => setWaiting(new Set()), [problems])

  const groups = useMemo(() => {
    const seen = new Map<string, number>()
    const all = (problems ?? []).map((problem): Item => {
      // Several files can have the same thing wrong with them.
      const own = [problem.key, problem.title, problem.text].join('\n')
      const n = seen.get(own) ?? 0
      seen.set(own, n + 1)
      return { id: own + '\n' + n, problem, kind: kindOf(problem) }
    })
    const place = ({ problem, kind }: Item) =>
      order.indexOf(problem.level) * kinds.length + kinds.indexOf(kind)
    all.sort((a, b) => place(a) - place(b))
    const open = all.filter((item) => !item.problem.silenced)
    const found: [View, Item[]][] = [
      ...kinds.map((kind): [View, Item[]] => [kind, open.filter((item) => item.kind === kind)]),
      ['Hidden', all.filter((item) => item.problem.silenced)],
    ]
    return new Map<View, Item[]>([['All', open], ...found.filter(([, items]) => items.length)])
  }, [problems])
  // The last one of a group can be gone.
  const view = groups.has(wanted) ? wanted : 'All'
  const items = groups.get(view)!
  const list = useList(
    'problems',
    columns,
    items,
    text,
    view === 'All' ? 'problems ' + profile.id : undefined,
  )

  // Only one row is in the way of Tab, and the arrow keys go to the others.
  const [here, setHere] = useState<string>()
  const start = (list.shown.find((item) => item.id === here) ?? list.shown[0])?.id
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

  const ways = new Map(list.shown.map((item) => [item.id, wayOf(item.problem)]))
  const names = (ids: string[]) => ids.map((id) => variants.get(id)?.name ?? id)
  /** Their buttons are off until it is done, or until a new check if it changes the profile. */
  async function solve(ids: string[], go: () => unknown) {
    setWaiting((all) => new Set([...all, ...ids]))
    const own = items.filter(({ id }) => ids.includes(id))
    await tellSolved(
      desk,
      profile.id,
      own.map(({ id, problem }) => [problem, ways.get(id)!]),
    )
    await go()
    const done = new Set(ids.filter((id) => !ways.get(id)!.changes))
    setWaiting((all) => new Set([...all].filter((id) => !done.has(id))))
  }
  function press(e: MouseEvent<HTMLElement>) {
    const button = (e.target as Element).closest<HTMLElement>('button[data-do]')
    const id = button?.closest<HTMLElement>(ROW)?.dataset.id
    const item = list.shown.find((item) => item.id === id)
    if (!button || !item) return
    const { problem } = item
    if (button.dataset.do === 'hide') void health.silence(problem, !problem.silenced)
    else if (button.dataset.do === 'list') {
      const mono = problem.files.length > 0
      setListing({ title: problem.title, names: mono ? problem.files : names(problem.mods), mono })
    } else {
      const { label, choices, go } = ways.get(item.id)!
      if (!choices) return void solve([item.id], go)
      // One page can have several mods, and only the person knows which one is meant.
      const items = choices.map(({ label, go }) => ({
        label,
        go: () => void solve([item.id], go),
      }))
      setMenu({ at: { anchor: button }, label, items })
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

  /** The mods that belong to a problem and are on their way. */
  const loadsOf = (way: Way | undefined) =>
    way?.pages?.filter((page) =>
      nexus.loads?.some((load) => load.modId === page && isOpen(load)),
    ) ?? []
  const line = (item: Item) => {
    const way = ways.get(item.id)
    const loads = loadsOf(way)
    const { files, mods } = item.problem
    return (
      <Line
        key={item.id}
        item={item}
        label={way?.label}
        title={way?.off ?? way?.title}
        why={way?.why}
        off={!!way?.off || waiting.has(item.id)}
        // The text names the first ones.
        more={files.length > 3 || (!files.length && mods.length > 5)}
        start={item.id === start}
        loads={
          loads.length
            ? loads.map((page) => <Download key={page} nexus={nexus} id={page} />)
            : undefined
        }
      />
    )
  }
  const easy =
    view === 'Hidden'
      ? []
      : [...ways].filter(
          ([id, way]) =>
            way && (way.enable || way.install || way.update) && !way.off && !waiting.has(id),
        )
  const every = together(easy.map(([, way]) => way!))
  const percent = learning?.total ? Math.floor((learning.done / learning.total) * 100) : 0
  return (
    <div className="at-logs">
      <nav className="at-librail at-lograil" aria-label="Kinds of problems">
        <div className="scroll">
          {[...groups].map(([name, items]) => (
            <RailLine
              key={name}
              name={name}
              about={name === 'All' || name === 'Hidden' ? undefined : about[name]}
              here={view === name}
              quiet={name === 'Hidden'}
              // The worst one is the first one.
              worst={
                name === 'All' || name === 'Hidden' ? undefined : levels[items[0].problem.level]
              }
              end={items.length ? items.length.toLocaleString('en-US') : undefined}
              go={() => setView(name)}
            />
          ))}
        </div>
      </nav>
      <div>
        <div className="at-tools at-logbar" role="toolbar" aria-label="Problems">
          <div>
            {every.count > 1 && (
              <button
                className="at-use t-small"
                {...hint(every.title)}
                onClick={() =>
                  void solve(
                    easy.map(([id]) => id),
                    every.go,
                  )
                }
              >
                Fix all {every.count.toLocaleString('en-US')}
              </button>
            )}
          </div>
          <div>
            {learning && (
              <Tool
                title={learning.stopping ? 'Atrium waits for the last answer' : 'Press to stop'}
                disabled={learning.stopping}
                onClick={health.stop}
              >
                Asking Nexus Mods {percent}%
              </Tool>
            )}
            <Tool disabled={checking} onClick={health.again}>
              {checking ? 'Checking' : 'Check again'}
            </Tool>
            <Tool title="Undo the last change (Ctrl+Z)" disabled={!undo} onClick={undo}>
              Undo
            </Tool>
            <Tool
              className="rare"
              title="Ask Nexus Mods what the mods of this profile need"
              disabled={!!learning}
              onClick={() => void health.learn()}
            >
              Check requirements
            </Tool>
            <Tool
              className="rare"
              title="Disables half of the mods until one is left"
              off={
                searching
                  ? 'End the other search first'
                  : profile.rows.filter((row) => row.enabled).length < 2
                    ? 'This needs two active mods'
                    : undefined
              }
              disabled={!desk}
              onClick={() => setDialog('find')}
            >
              Find a broken mod
            </Tool>
            <Tool
              className="rare"
              title="Reads every file of the library and of the last deploy"
              disabled={!desk}
              onClick={() => setDialog('every')}
            >
              Check library files
            </Tool>
            <Tool
              className="rare"
              title="Reads every file of the game"
              disabled={!desk}
              onClick={() => setDialog('game')}
            >
              Check Skyrim’s folder
            </Tool>
            <More />
          </div>
          {health.unlearned && (
            <p className="t-small muted">
              Atrium could not check what some mods need. {health.unlearned}
            </p>
          )}
        </div>
        {!items.length ? (
          <Empty text="No problems." />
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
            {list.shown.map(line)}
            {!list.shown.length && <p className="at-none t-small">No problems match.</p>}
          </div>
        )}
      </div>
      {menu && <Menu {...menu} close={closeMenu} />}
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
    </div>
  )
}

const Line = memo(function Line({
  item: { id, problem },
  label,
  title,
  why,
  off,
  more,
  start,
  loads,
}: {
  item: Item
  /** The button that helps, if there is one. */
  label: string | undefined
  title: string | undefined
  why: string | undefined
  off: boolean
  /** Whether it is about more than its text names. */
  more: boolean
  /** Tab goes to this one. */
  start: boolean
  /** How far the downloads are that would help. */
  loads: ReactNode
}) {
  const { level, need, choices, silenced } = problem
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
          {choices ? why && ' ' + why : need?.note && ` “${need.note}”`}
        </span>
        {loads}
      </span>
      <span role="gridcell" className="acts">
        {more && (
          <button className="at-tool t-small" data-do="list" tabIndex={tab}>
            Show all
          </button>
        )}
        <button
          className="at-tool t-small hide"
          data-do="hide"
          tabIndex={tab}
          disabled={blocked}
          {...hint(blocked ? 'It stops Skyrim, so it always shows' : undefined)}
        >
          {silenced ? 'Show' : 'Hide'}
        </button>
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
      </span>
    </div>
  )
})
