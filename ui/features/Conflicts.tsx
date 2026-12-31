import {
  useEffect,
  useMemo,
  useRef,
  useState,
  type CSSProperties,
  type KeyboardEvent,
  type ReactNode,
} from 'react'
import { flushSync } from 'react-dom'
import { Arrow, Icon } from '../icons'
import { Confirm, Menu, type MenuAt } from './Dialog'
import { Empty } from './Empty'
import { bytes } from './format'
import { Lines, type LinesApi, type Placed } from './Lines'
import { useList, type Column } from './List'
import type { Shown } from './Mods'
import type { PreviewApi } from '../preview'
import {
  decide,
  decideAll,
  judge,
  Loop,
  pick,
  type Conflicts as Found,
  type Pair,
  type Shared,
} from './pairs'
import { Tool } from './Toolbar'
import { allOpen, isOpen, linesOf, treeOf, type Branch, type Line, type Ways } from './tree'
import { hint } from './Hint'
import { Packed } from './Packed'
import { count, list as listed } from './words'

const views = { mods: 'Mods', files: 'Files', archives: 'Archives' }
export type View = keyof typeof views
type Judge = ReturnType<typeof judge>

export function Conflicts({
  view,
  setView,
  undo,
  at,
  profile,
  variants,
  conflicts,
  plugins,
  report,
  change,
  go,
  preview,
}: Shown & {
  view: View
  setView: (view: View) => void
  undo?: () => void
  preview: PreviewApi | undefined
}) {
  const { policy, rows } = profile
  const judged = useMemo(() => judge(policy), [policy])
  const [only, setOnly] = useState<string | null>(null)
  const [goal, setGoal] = useState<{ pair: string } | null>(null)
  const [error, setError] = useState('')
  const [asking, setAsking] = useState(false)
  const turned = useRef(false)
  const names = useMemo(
    () => new Map([...variants.values()].map((mod) => [mod.modId, mod.name])),
    [variants],
  )
  const active = useMemo(
    () => new Set(rows.filter((r) => r.enabled).map((r) => variants.get(r.variantId)!.modId)),
    [rows, variants],
  )

  const open = useMemo(
    () => conflicts.pairs.filter((pair) => judged.winner(pair) < 0),
    [conflicts, judged],
  )

  if (report?.cycle.length) {
    const loop = report.cycle.map((id) => variants.get(id)!.modId)
    const steps = new Set(loop.slice(1).map((id, i) => loop[i] + ' ' + id))
    const mods = [...new Set(loop)].map((id) => names.get(id)!)
    const rules = policy.rules.filter((r) => !steps.has(r.before + ' ' + r.after))
    return (
      <Empty text={`${listed(mods, 8)} would each have to win over the next.`}>
        <button
          className="at-btn t-strong primary"
          onClick={() => change({ policy: { ...policy, rules } })}
        >
          Clear these winners
        </button>
      </Empty>
    )
  }
  const archives = preview && !!report?.analysis?.archives.length
  if (!conflicts.pairs.length && !archives)
    return plugins ? (
      <Empty text="No conflicts." />
    ) : (
      <Empty late text="The mods are not checked yet." />
    )

  /** Everything in one press is one step back. */
  function settle(next: () => typeof policy) {
    setError('')
    try {
      change({ policy: next() })
    } catch (err) {
      if (!(err instanceof Loop)) throw err
      const mods = err.mods.map((id) => names.get(id)!)
      setError(`${listed(mods, 8)} would each have to win over the next. Change one of them first.`)
    }
  }
  function orderWins() {
    const place = new Map((report?.order ?? rows).map((row, i) => [row.variantId, i]))
    const later = ({ mods: [a, b] }: Pair) =>
      (place.get(a.id) ?? 0) > (place.get(b.id) ?? 0) ? 0 : 1
    settle(() => decideAll(policy, open, later, active))
  }
  function turn(to: typeof view) {
    turned.current = to !== view
    setView(to)
  }
  const keys = Object.keys(views) as View[]
  const tabs = (
    <div
      className="at-switch t-small"
      role="tablist"
      aria-label="Show conflicts by"
      onKeyDown={(e: KeyboardEvent<HTMLElement>) => {
        if (e.key !== 'ArrowLeft' && e.key !== 'ArrowRight') return
        const at = keys.indexOf(view) + (e.key === 'ArrowLeft' ? -1 : 1)
        turn(keys[(at + keys.length) % keys.length])
      }}
    >
      {keys.map((key) => (
        <button
          key={key}
          role="tab"
          aria-selected={key === view}
          tabIndex={key === view ? 0 : -1}
          // Each list draws the tabs again.
          ref={(el) => {
            if (!el || !turned.current || key !== view) return
            turned.current = false
            el.focus()
          }}
          onClick={() => turn(key)}
        >
          {views[key]}
        </button>
      ))}
    </div>
  )
  const bar = (label: string, tools: ReactNode) => (
    <div className="at-tools at-logbar" role="toolbar" aria-label={label}>
      <div>
        {tabs}
        {tools}
        {error && (
          <p className="at-fail t-small" role="alert">
            <Icon name="cross" />
            {error}
          </p>
        )}
      </div>
      <div>
        <Tool title="Undo the last change (Ctrl+Z)" disabled={!undo} onClick={undo}>
          Undo
        </Tool>
      </div>
    </div>
  )
  return (
    <>
      <Pairs
        shown={view === 'mods'}
        bar={(filters) =>
          bar(
            'Mods in conflict',
            <>
              <Tool className="primary" off="Atrium does not know which files are newer yet">
                Use suggestions
              </Tool>
              <Tool
                title="In each unresolved pair, let the mod lower in the mod order win"
                disabled={!open.length}
                onClick={orderWins}
              >
                Use mod order
              </Tool>
              <Tool
                title="Clear every winner you picked"
                disabled={!policy.rules.length && !Object.keys(policy.overrides).length}
                onClick={() => setAsking(true)}
              >
                Start over
              </Tool>
              <hr />
              {filters}
            </>,
          )
        }
        pairs={conflicts.pairs}
        left={open.length}
        judged={judged}
        goal={goal}
        start={at && names.get(at)}
        decide={(pair, winner) => settle(() => decide(policy, pair, winner, active))}
        files={(pair) => {
          setOnly(pair.id)
          setView('files')
        }}
      />
      <Files
        key={only}
        shown={view === 'files'}
        bar={(filters) => bar('Files in conflict', filters)}
        conflicts={conflicts}
        judged={judged}
        only={only}
        setOnly={setOnly}
        pick={(files, winner) => settle(() => pick(policy, files, winner))}
        visit={(file) => {
          const pair = conflicts.byFile.get(file.key)!.find((pair) => judged.winner(pair) < 0)
          if (!pair) return
          setGoal({ pair: pair.id })
          setView('mods')
        }}
      />
      {preview && (
        <Packed
          shown={view === 'archives'}
          bar={(tools) => bar('Files in archives', tools)}
          api={preview}
          {...{ profile, report, variants, go }}
        />
      )}
      {asking && (
        <Confirm
          title="Start over"
          action="Clear all winners"
          close={() => setAsking(false)}
          go={() => {
            setAsking(false)
            settle(() => ({ rules: [], overrides: {} }))
          }}
        >
          Every winner you picked is cleared, also those of single files. Undo brings them back.
        </Confirm>
      )}
    </>
  )
}

const Status = ({ text, role = 'cell' }: { text: string; role?: string }) => (
  <span role={role} className="set t-small">
    {text}
  </span>
)

type PairItem = { pair: Pair; winner: number }
const pairColumns: Column<PairItem>[] = [
  { label: 'Status', value: ({ winner }) => (winner < 0 ? 'Unresolved' : 'Resolved') },
  { label: 'Name', find: 'Search mods', value: ({ pair }) => pair.mods[0].name },
  { label: 'Conflicts with', grow: true, value: ({ pair }) => pair.mods[1].name },
  { label: 'Files', grow: 70, value: ({ pair }) => pair.files.length },
  { label: 'Type', grow: true, value: ({ pair }) => pair.kinds },
  { label: '', name: 'Clear' },
]
const pairText = ({ pair }: PairItem) => pair.mods.map((mod) => mod.name).join(' ')

function Pairs({
  shown,
  bar,
  pairs,
  left,
  judged,
  goal,
  start,
  decide,
  files,
}: {
  shown: boolean
  bar: (filters: ReactNode) => ReactNode
  pairs: Pair[]
  /** How many of them have no winner. */
  left: number
  judged: Judge
  /** The pair to go to. */
  goal: { pair: string } | null
  /** What to search for at first. */
  start: string | undefined
  decide: (pair: Pair, winner: number) => void
  files: (pair: Pair) => void
}) {
  const table = useRef<HTMLDivElement>(null)
  const drawn = useRef<LinesApi>(null)
  const [filter, setFilter] = useState<{ open: boolean }>({ open: false })
  const latest = useRef(judged)
  latest.current = judged
  // The order and the filter only follow when a filter is pressed, so that nothing moves away
  // from under the pointer.
  const still = useMemo(() => {
    const open = new Set(pairs.filter((p) => latest.current.winner(p) < 0).map((p) => p.id))
    const order = [...pairs].sort(
      (a, b) => Number(open.has(b.id)) - Number(open.has(a.id)) || b.files.length - a.files.length,
    )
    return { open, place: new Map(order.map((pair, i) => [pair.id, i])) }
  }, [pairs.length, filter])
  const items = useMemo(() => {
    const all = pairs.map((pair): PairItem => ({ pair, winner: judged.winner(pair) }))
    const { place, open } = still
    return all
      .filter((item) => !filter.open || item.winner < 0 || open.has(item.pair.id))
      .sort((a, b) => (place.get(a.pair.id) ?? 0) - (place.get(b.pair.id) ?? 0))
  }, [pairs, judged, still, filter])
  const list = useList('pairs', pairColumns, items, pairText)
  const { setQuery } = list
  const heights = useMemo(() => list.shown.map(() => 32), [list.shown])
  const there = useRef(list.shown)
  there.current = list.shown
  useEffect(() => {
    if (start) setQuery(start)
  }, [start, setQuery])
  useEffect(() => {
    if (!goal) return
    setQuery('')
    setFilter({ open: false })
    requestAnimationFrame(() => {
      const at = there.current.findIndex(({ pair }) => pair.id === goal.pair)
      // Only the lines in view are there to take the focus.
      flushSync(() => drawn.current?.show(at))
      table.current
        ?.querySelector<HTMLElement>(`[data-line="${at}"] .at-side`)
        ?.focus({ preventScroll: true })
    })
  }, [goal, setQuery])
  if (!shown) return null

  function row(at: number, placed: Placed) {
    const { pair, winner } = list.shown[at]
    return (
      <div
        key={pair.id}
        role="row"
        aria-rowindex={at + 2}
        className={'at-mod' + (winner < 0 ? ' todo' : '')}
        data-pair={pair.id}
        {...placed}
      >
        <Status text={winner < 0 ? 'Unresolved' : 'Resolved'} />
        {pair.mods.map((mod, i) => (
          <span key={mod.id} role="cell" className={'side ' + 'ab'[i]}>
            <button
              className="at-side t-body"
              aria-pressed={winner === i}
              {...hint(`Let ${mod.name} win`)}
              onClick={() => winner !== i && decide(pair, i)}
            >
              <span className={i ? '' : 'name'}>{mod.name}</span>
            </button>
          </span>
        ))}
        <span role="cell">
          <button
            className="at-link files t-num"
            {...hint('Show these files')}
            onClick={() => files(pair)}
          >
            {pair.files.length.toLocaleString('en-US')}
            <Arrow />
          </button>
        </span>
        <span role="cell" className="t-small muted" data-hint={pair.kinds}>
          {pair.kinds}
        </span>
        <span role="cell">
          {judged.ruled(pair) && (
            <button
              className="clear"
              {...hint('Clear winner')}
              aria-label={`Clear the winner of ${pair.mods[0].name} and ${pair.mods[1].name}`}
              onClick={(e) => {
                e.currentTarget.closest('.at-mod')!.querySelector<HTMLElement>('.at-side')!.focus()
                decide(pair, -1)
              }}
            >
              <Icon name="restore" />
            </button>
          )}
        </span>
      </div>
    )
  }
  return (
    <>
      {bar(
        <>
          <Tool pressed={!filter.open} onClick={() => setFilter({ open: false })}>
            All {pairs.length.toLocaleString('en-US')}
          </Tool>
          <Tool
            title="Pairs with no winner yet"
            pressed={filter.open}
            onClick={() => setFilter({ open: !filter.open })}
          >
            Unresolved <b>{left.toLocaleString('en-US')}</b>
          </Tool>
        </>,
      )}
      <div
        ref={table}
        role="table"
        aria-label="Mods in conflict"
        aria-rowcount={list.shown.length + 1}
        className="at-sheet table at-mods at-pairs"
        style={list.style}
      >
        {list.head}
        <Lines heights={heights} api={drawn}>
          {row}
        </Lines>
        {!list.shown.length && (
          <p className="at-none t-small">
            {list.query
              ? 'No mods match.'
              : pairs.length
                ? 'Every pair has a winner.'
                : 'No conflicts.'}
          </p>
        )}
      </div>
    </>
  )
}

type FileItem = {
  file: Shared
  name: string
  state: 'Unresolved' | 'Override' | 'Resolved'
  winner?: Shared['mods'][number]
  also: string
}
const fileColumns: Column<FileItem>[] = [
  { label: 'Status', value: ({ state }) => state },
  { label: 'Name', find: 'Search files and mods', value: ({ name }) => name },
  { label: 'Winner', grow: true, value: ({ winner }) => winner?.mod.name },
  { label: 'Also in', grow: true, value: ({ also }) => also },
  { label: 'Size', grow: true, value: ({ winner }) => winner?.bytes },
  { label: '', name: 'Undo' },
]
const fileText = ({ file }: FileItem) =>
  file.path + ' ' + file.mods.map(({ mod }) => mod.name).join(' ')
type Want = 'all' | 'open' | 'picked'
const wants: Record<Want, (item: FileItem) => boolean> = {
  all: () => true,
  open: ({ state }) => state === 'Unresolved',
  picked: ({ state }) => state === 'Override',
}

const OPEN: Ways = { all: true, turned: new Set() }
const SHUT: Ways = { all: false, turned: new Set() }
const NONE: FileItem[] = []

function Files({
  shown,
  bar,
  conflicts,
  judged,
  only,
  setOnly,
  pick,
  visit,
}: {
  shown: boolean
  bar: (filters: ReactNode) => ReactNode
  conflicts: Found
  judged: Judge
  /** Only the files of this pair. */
  only: string | null
  setOnly: (pair: string | null) => void
  pick: (files: Shared[], winner: Shared['mods'][number]['mod'] | null) => void
  visit: (file: Shared) => void
}) {
  const pair = conflicts.pairs.find((pair) => pair.id === only)
  const files = pair?.files ?? conflicts.files
  const all = useMemo(
    () =>
      files.map((file): FileItem => {
        const { mod, picked } = judged.file(file)
        const cut = file.path.lastIndexOf('/')
        return {
          file,
          name: file.path.slice(cut + 1),
          state: !mod ? 'Unresolved' : picked ? 'Override' : 'Resolved',
          winner: file.mods.find((m) => m.mod === mod),
          also: file.mods.flatMap((m) => (m.mod === mod ? [] : [m.mod.name])).join(', '),
        }
      }),
    [files, judged],
  )
  const latest = useRef(all)
  latest.current = all
  const [filter, setFilter] = useState<{ want: Want }>({ want: 'all' })
  /** What the person opened and closed, for each filter and search. */
  const [turned, setTurned] = useState<Record<string, Ways>>({})
  const [active, setActive] = useState('')
  const [menu, setMenu] = useState<{ at: MenuAt; line: string; items: FileItem[] } | null>(null)
  const table = useRef<HTMLDivElement>(null)
  const drawn = useRef<LinesApi>(null)
  const going = useRef(false)
  // As in the other view, files stay where they are until a filter is pressed.
  const still = useMemo(() => {
    const keys = (want: Want) =>
      new Set(latest.current.filter(wants[want]).map(({ file }) => file.key))
    return { seen: keys(filter.want), picked: keys('picked'), todo: keys('open') }
  }, [files.length, filter])
  const items = useMemo(() => {
    const { seen, picked } = still
    const own = all.filter((item) => seen.has(item.file.key) || wants[filter.want](item))
    // Sorting keeps the order of equal ones.
    return own.sort((a, b) => Number(picked.has(b.file.key)) - Number(picked.has(a.file.key)))
  }, [all, still, filter])
  const list = useList('files', fileColumns, items, fileText)
  const found = shown ? list.shown : NONE
  const tree = useMemo(
    () =>
      treeOf(
        found,
        ({ file }) => file.path,
        ({ file }) => still.todo.has(file.key),
      ),
    [found, still],
  )
  const sums = useMemo(() => new Map<string, Sum>(), [tree])
  // A search opens the way to what it finds, and a short list is open from the start.
  const few = (only || filter.want !== 'all') && still.seen.size <= 20
  const mode = list.query ? 'search ' + list.query : filter.want
  const ways = turned[mode] ?? (list.query || few ? OPEN : SHUT)
  const lines = useMemo(() => linesOf(tree, ways, ({ file }) => file.key), [tree, ways])
  const heights = useMemo(
    () => lines.map(({ file, branch }) => (file ? 28 : branch.kind ? 34 : 30)),
    [lines],
  )
  const at = Math.max(
    0,
    lines.findIndex(({ key }) => key === active),
  )
  useEffect(() => {
    if (!going.current) return
    going.current = false
    table.current?.querySelector<HTMLElement>(`[data-line="${at}"]`)?.focus({ preventScroll: true })
  })
  if (!shown) return null

  const setWays = (next: Ways) => setTurned({ ...turned, [mode]: next })
  function turn({ key }: Branch<FileItem>) {
    const next = new Set(ways.turned)
    if (!next.delete(key)) next.add(key)
    setWays({ ...ways, turned: next })
  }
  function goTo(to: number) {
    if (!lines[to]) return
    going.current = true
    setActive(lines[to].key)
    drawn.current!.show(to)
  }
  function onKeyDown(e: KeyboardEvent<HTMLElement>) {
    const target = e.target as HTMLElement
    const row = target.closest<HTMLElement>('[data-line]')
    if (!row || e.ctrlKey || e.altKey || e.metaKey || e.shiftKey) return
    const at = Number(row.dataset.line)
    const { file, branch, parent } = lines[at]
    const opened = !file && isOpen(branch, ways)
    const keys: Record<string, () => void> = {
      ArrowDown: () => goTo(at + 1),
      ArrowUp: () => goTo(at - 1),
      Home: () => goTo(0),
      End: () => goTo(lines.length - 1),
      ArrowRight: () => (opened ? goTo(at + 1) : !file && turn(branch)),
      ArrowLeft: () => (opened ? turn(branch) : goTo(parent)),
    }
    // A button in the line takes these for itself.
    if (target === row)
      keys.Enter = keys[' '] = () =>
        file ? row.querySelector<HTMLElement>('.at-link')!.click() : turn(branch)
    if (!keys[e.key]) return
    e.preventDefault()
    keys[e.key]()
  }
  const every = lines.length > 0 && allOpen(tree, ways)
  const picked = all.filter(wants.picked)
  function press(want: Want) {
    const next = want === filter.want ? 'all' : want
    setFilter({ want: next })
    // Coming back to all files finds the folders as they were.
    setTurned((old): typeof old => (old.all ? { all: old.all } : {}))
  }
  function sumOf({ key, all }: Branch<FileItem>): Sum {
    let sum = sums.get(key)
    if (!sum) sums.set(key, (sum = sumUp(all)))
    return sum
  }
  /** The part of a line that is for the mouse and, in the line with the focus, for Tab. */
  function cells(line: Line<FileItem>, tab: number) {
    const { file, branch, key } = line
    const items = () => (file ? [file] : branch.all)
    const sum = file ? undefined : sumOf(branch)
    const label = sum ? sum.label : file!.winner?.mod.name
    const also = sum ? sum.rest : file!.also
    return (
      <>
        <span role="gridcell" className="w">
          {label ? (
            <button
              className="at-link down t-small"
              tabIndex={tab}
              aria-haspopup="menu"
              aria-expanded={menu?.line === key}
              {...hint(sum?.title)}
              onClick={(e) => {
                e.stopPropagation()
                const own = items().filter(({ winner }) => winner)
                const anchor = e.currentTarget
                setMenu(menu?.line === key ? null : { at: { anchor }, line: key, items: own })
              }}
            >
              <span data-hint={label}>{label}</span>
              <Arrow />
            </button>
          ) : (
            <button
              className="at-link go t-small"
              tabIndex={tab}
              {...hint('Pick a winner between the mods first')}
              onClick={(e) => {
                e.stopPropagation()
                visit(items()[0].file)
              }}
            >
              <span>Resolve in Mods</span>
              <Arrow />
            </button>
          )}
        </span>
        <span role="gridcell" className="v t-small muted" data-hint={also}>
          {also}
        </span>
        {file && (
          <span role="gridcell" className="z t-num muted">
            {file.winner && bytes(file.winner.bytes)}
          </span>
        )}
        <span role="gridcell" className="u">
          {(sum ? sum.picked : file!.state === 'Override') && (
            <button
              className="clear"
              tabIndex={tab}
              data-hint="Undo override"
              aria-label="Undo override"
              onClick={(e) => {
                e.stopPropagation()
                e.currentTarget.closest('.at-mod')!.querySelector<HTMLElement>('.at-link')?.focus()
                pick(
                  items().map(({ file }) => file),
                  null,
                )
              }}
            >
              <Icon name="restore" />
            </button>
          )}
        </span>
      </>
    )
  }
  function row(n: number, placed: Placed) {
    const line = lines[n]
    const { file, branch, level, key } = line
    const { kind, head, name, path, deep, all } = branch
    const left = file ? Number(wants.open(file)) : sumOf(branch).left
    const has = {
      ...{ role: 'row', 'data-line': n, 'aria-level': level, 'aria-rowindex': n + 2 },
      tabIndex: n === at ? 0 : -1,
      style: { ...placed.style, '--deep': deep } as CSSProperties,
    }
    const is = (...names: (string | false)[]) =>
      ['at-mod', ...names, left > 0 && 'todo'].filter(Boolean).join(' ')
    if (file)
      return (
        <div
          key={key}
          {...has}
          className={is('f', kind && 'near', file.state === 'Override' && 'over')}
        >
          <Status role="gridcell" text={file.state} />
          <span role="gridcell" className="name t-small" data-hint={file.file.path}>
            {file.name}
          </span>
          {cells(line, has.tabIndex)}
        </div>
      )
    return (
      <div
        key={key}
        {...has}
        className={is(!head && 'dir', kind && 'kind')}
        aria-expanded={isOpen(branch, ways)}
        onClick={() => turn(branch)}
      >
        <Status
          role="gridcell"
          text={left ? left.toLocaleString('en-US') + ' unresolved' : 'Resolved'}
        />
        <span
          role="gridcell"
          className={'path' + (kind ? '' : ' t-small')}
          data-hint={kind ? undefined : path}
        >
          <span className="at-open">
            <Arrow />
          </span>
          <span>{name}</span>
          <span className="t-small">{all.length.toLocaleString('en-US')}</span>
        </span>
        {!head && cells(line, has.tabIndex)}
      </div>
    )
  }
  const filters: [Want, string, string | undefined][] = [
    ['all', 'All', undefined],
    ['open', 'Unresolved', 'Files with no winner yet'],
    ['picked', 'Overrides', 'Files you picked by hand'],
  ]
  return (
    <>
      {bar(
        <>
          {filters.map(([want, label, title]) => (
            <Tool
              key={want}
              title={title}
              pressed={filter.want === want}
              onClick={() => press(want)}
            >
              {label} <b>{all.filter(wants[want]).length.toLocaleString('en-US')}</b>
            </Tool>
          ))}
          <hr />
          <Tool disabled={!lines.length} onClick={() => setWays(every ? SHUT : OPEN)}>
            {every ? 'Close all' : 'Open all'}
          </Tool>
          <Tool
            title="Give every file back to the mod that wins its pair"
            disabled={!picked.length}
            onClick={() =>
              pick(
                picked.map(({ file }) => file),
                null,
              )
            }
          >
            Clear overrides
          </Tool>
          {pair && (
            <Tool
              className="only"
              title="Show the files of every pair"
              onClick={() => setOnly(null)}
            >
              <span>{pair.mods.map((mod) => mod.name).join(' and ')}</span>
              <Icon name="cross" />
            </Tool>
          )}
        </>,
      )}
      <div
        ref={table}
        role="treegrid"
        aria-label="Files in conflict"
        aria-rowcount={lines.length + 1}
        className="at-sheet table at-mods at-files"
        style={list.style}
        onKeyDown={onKeyDown}
        onFocus={(e) => {
          const row = e.target.closest<HTMLElement>('[data-line]')
          if (row) setActive(lines[Number(row.dataset.line)].key)
        }}
      >
        {list.head}
        <Lines heights={heights} api={drawn}>
          {row}
        </Lines>
        {!lines.length && (
          <p className="none t-small">
            {list.query
              ? 'No files match.'
              : { all: 'No conflicts.', open: 'Every file has a winner.', picked: 'No overrides.' }[
                  filter.want
                ]}
          </p>
        )}
      </div>
      {menu && (
        <Menu
          at={menu.at}
          id="at-owners"
          label="Winner"
          close={() => setMenu(null)}
          items={owners(menu.items).map(({ mod, items }) => {
            const checked = menu.items.every(({ winner }) => winner?.mod === mod)
            const own = items.map(({ file }) => file)
            const [{ file }] = items
            const size = file.mods.find((m) => m.mod === mod)!.bytes
            return {
              label: mod.name,
              hint: menu.items.length > 1 ? count(own.length, 'file') : bytes(size),
              checked,
              go: () => pick(own, checked ? null : mod),
            }
          })}
        />
      )}
    </>
  )
}

/** What the line of a folder says about the files below it. */
type Sum = { left: number; picked: boolean; label: string; title?: string; rest: string }
function sumUp(items: FileItem[]): Sum {
  const won = new Map<string, number>()
  const having = new Set<string>()
  for (const { winner, file } of items) {
    if (winner) won.set(winner.mod.name, (won.get(winner.mod.name) ?? 0) + 1)
    for (const { mod } of file.mods) having.add(mod.name)
  }
  const most = [...won].sort(([, a], [, b]) => b - a)
  const more = most.length > 1
  return {
    left: items.filter(wants.open).length,
    picked: items.some(wants.picked),
    label: most.length ? most[0][0] + (more ? ` +${most.length - 1}` : '') : '',
    title: more ? most.map(([mod, n]) => `${mod}: ${n}`).join('\n') : undefined,
    rest: [...having].filter((name) => !won.has(name)).join(', '),
  }
}

/** Every mod with one of these files, and which of them it has. */
function owners(items: FileItem[]) {
  const found = new Map<string, { mod: Shared['mods'][number]['mod']; items: FileItem[] }>()
  for (const item of items) {
    for (const { mod } of item.file.mods) {
      const own = found.get(mod.id)
      if (own) own.items.push(item)
      else found.set(mod.id, { mod, items: [item] })
    }
  }
  return [...found.values()]
}
