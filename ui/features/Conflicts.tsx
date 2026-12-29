import { useEffect, useMemo, useRef, useState, type KeyboardEvent, type ReactNode } from 'react'
import { Arrow, Icon } from '../icons'
import { Confirm, Menu, type MenuAt } from './Dialog'
import { Empty } from './Empty'
import { bytes } from './format'
import { useList, type Column } from './List'
import type { Shown } from './Mods'
import type { PreviewApi } from '../preview'
import {
  allKinds,
  decide,
  judge,
  kindOf,
  Loop,
  pick,
  type Conflicts as Found,
  type Pair,
  type Shared,
} from './pairs'
import { Tool } from './Toolbar'
import { hint } from './Hint'
import { Packed } from './Packed'
import { count, list as listed } from './words'

const views = { mods: 'Mods', files: 'Files', archives: 'Archives' }
export type View = keyof typeof views
type Judge = ReturnType<typeof judge>
/** Opening more rows than this at once would freeze the window. */
const MOST = 5000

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
    return plugins ? <Empty text="No conflicts" /> : <Empty text="" />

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
  const open = conflicts.pairs.filter((pair) => judged.winner(pair) < 0)
  function orderWins() {
    const place = new Map((report?.order ?? rows).map((row, i) => [row.variantId, i]))
    settle(() =>
      open.reduce((policy, pair) => {
        const [a, b] = pair.mods.map((mod) => place.get(mod.id) ?? 0)
        try {
          return decide(policy, pair, a > b ? 0 : 1, active)
        } catch {
          // The rules want it the other way round, and the person has to say so.
          return policy
        }
      }, policy),
    )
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

const Status = ({ text }: { text: string }) => (
  <span role="cell" className="set t-small">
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
  judged,
  goal,
  start,
  decide,
  files,
}: {
  shown: boolean
  bar: (filters: ReactNode) => ReactNode
  pairs: Pair[]
  judged: Judge
  /** The pair to go to. */
  goal: { pair: string } | null
  /** What to search for at first. */
  start: string | undefined
  decide: (pair: Pair, winner: number) => void
  files: (pair: Pair) => void
}) {
  const table = useRef<HTMLDivElement>(null)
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
  useEffect(() => {
    if (start) setQuery(start)
  }, [start, setQuery])
  useEffect(() => {
    if (!goal) return
    setQuery('')
    setFilter({ open: false })
    requestAnimationFrame(() => {
      const row = table.current?.querySelector(`[data-pair="${CSS.escape(goal.pair)}"]`)
      row?.scrollIntoView?.({ block: 'center' })
      row?.querySelector<HTMLElement>('.at-side')?.focus()
    })
  }, [goal, setQuery])
  if (!shown) return null

  const left = pairs.filter((pair) => judged.winner(pair) < 0).length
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
        className="at-sheet table at-mods at-pairs"
        style={list.style}
      >
        {list.head}
        {list.shown.map(({ pair, winner }) => (
          <div
            key={pair.id}
            role="row"
            className={'at-mod' + (winner < 0 ? ' todo' : '')}
            data-pair={pair.id}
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
                    e.currentTarget
                      .closest('.at-mod')!
                      .querySelector<HTMLElement>('.at-side')!
                      .focus()
                    decide(pair, -1)
                  }}
                >
                  <Icon name="restore" />
                </button>
              )}
            </span>
          </div>
        ))}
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
  dir: string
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
          dir: file.path.slice(0, Math.max(cut, 0)),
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
  const [open, setOpen] = useState<Set<string>>(new Set())
  const [closed, setClosed] = useState<Set<string>>(new Set())
  const [menu, setMenu] = useState<{ at: MenuAt; items: FileItem[] } | null>(null)
  // As in the other view, files stay where they are until a filter is pressed.
  const still = useMemo(() => {
    const items = latest.current
    const seen = new Set(items.filter(wants[filter.want]).map(({ file }) => file.key))
    const picked = new Set(items.filter(wants.picked).map(({ file }) => file.key))
    const todo = new Set(items.filter(wants.open).map(({ dir }) => dir.toLowerCase()))
    return { seen, picked, todo }
  }, [files.length, filter])
  const items = useMemo(() => {
    const { seen, picked } = still
    const own = all.filter((item) => seen.has(item.file.key) || wants[filter.want](item))
    // Sorting keeps the order of equal ones.
    return own.sort((a, b) => Number(picked.has(b.file.key)) - Number(picked.has(a.file.key)))
  }, [all, still, filter])
  // A short list is open from the start.
  useEffect(() => {
    const few = (only || filter.want !== 'all') && still.seen.size <= 20
    const own = latest.current.filter(({ file }) => still.seen.has(file.key))
    setOpen(new Set(few ? own.map(({ dir }) => dir.toLowerCase()) : []))
  }, [only, filter, still])
  const list = useList('files', fileColumns, items, fileText)
  if (!shown) return null

  const folders = new Map<string, { key: string; name: string; kind: string; items: FileItem[] }>()
  for (const item of list.shown) {
    const key = item.dir.toLowerCase()
    let folder = folders.get(key)
    if (!folder) {
      const kind = kindOf(item.file.path)
      const top = kind === 'Other' ? item.dir : item.dir.split('/').slice(1).join('/')
      folders.set(key, (folder = { key, name: top || 'Not in a folder', kind, items: [] }))
      // Plugins, archives and others can stand side by side without a folder.
    }
    folder.items.push(item)
  }
  const first = (key: string) => Number(!still.todo.has(key))
  const kinds = allKinds
    .map((name) => {
      const own = [...folders.values()].filter((folder) => folder.kind === name)
      own.sort((a, b) => first(a.key) - first(b.key) || a.key.localeCompare(b.key))
      const flat = own.length === 1 && own[0].name === 'Not in a folder'
      return { name, own, flat }
    })
    .filter(({ own }) => own.length)
    .sort((a, b) => first(a.own[0].key) - first(b.own[0].key))
  const flip = (set: Set<string>, key: string) => {
    const next = new Set(set)
    if (!next.delete(key)) next.add(key)
    return next
  }
  const live = [...folders.keys()]
  const every = live.length > 0 && live.every((key) => open.has(key))
  const picked = all.filter(wants.picked)
  const press = (want: Want) => setFilter({ want: want === filter.want ? 'all' : want })
  const tally = (items: FileItem[]) => {
    const left = items.filter(wants.open).length
    return left ? left.toLocaleString('en-US') + ' unresolved' : 'Resolved'
  }
  const todo = (items: FileItem[]) => (items.some(wants.open) ? ' todo' : '')
  const choose = (anchor: HTMLElement, items: FileItem[]) =>
    setMenu(menu?.at.anchor === anchor ? null : { at: { anchor }, items })
  const giveUp = (items: FileItem[]) => (
    <span role="cell" className="u">
      {items.some(wants.picked) && (
        <button
          className="clear"
          data-hint="Undo override"
          aria-label="Undo override"
          onClick={(e) => {
            e.stopPropagation()
            e.currentTarget.closest('.at-mod')!.querySelector<HTMLElement>('.at-link')?.focus()
            pick(
              items.map(({ file }) => file),
              null,
            )
          }}
        >
          <Icon name="restore" />
        </button>
      )}
    </span>
  )
  const winner = (items: FileItem[], label: string, title?: string) => (
    <span role="cell" className="w">
      {label ? (
        <button
          className="at-link down t-small"
          aria-haspopup="menu"
          aria-expanded={
            menu?.items[0].file === items[0].file && menu.items.length === items.length
          }
          {...hint(title)}
          onClick={(e) => {
            e.stopPropagation()
            choose(e.currentTarget, items)
          }}
        >
          <span data-hint={label}>{label}</span>
          <Arrow />
        </button>
      ) : (
        <button
          className="at-link go t-small"
          {...hint('Pick a winner between the mods first')}
          onClick={(e) => {
            e.stopPropagation()
            visit(items[0].file)
          }}
        >
          <span>Resolve in Mods</span>
          <Arrow />
        </button>
      )}
    </span>
  )
  const opener = (label: string, isOpen: boolean) => (
    <button className="at-open" aria-label={label} aria-expanded={isOpen}>
      <Arrow />
    </button>
  )

  function folder({ key, name, items }: (typeof kinds)[number]['own'][number], flat?: string) {
    const isOpen = !!list.query || open.has(key)
    const won = new Map<string, number>()
    for (const { winner } of items) {
      if (winner) won.set(winner.mod.name, (won.get(winner.mod.name) ?? 0) + 1)
    }
    const most = [...won].sort(([, a], [, b]) => b - a)
    const label = most.length ? most[0][0] + (most.length > 1 ? ` +${most.length - 1}` : '') : ''
    const having = new Set(items.flatMap(({ file }) => file.mods.map(({ mod }) => mod.name)))
    const rest = [...having].filter((name) => !won.has(name)).join(', ')
    const ready = items.filter(({ winner }) => winner)
    return [
      <div
        key={key}
        role="row"
        className={'at-mod dir' + (flat ? ' kind' : '') + todo(items)}
        onClick={() => setOpen(flip(open, key))}
      >
        <Status text={tally(items)} />
        <span role="cell" className={'path' + (flat ? '' : ' t-small')} data-hint={items[0].dir}>
          {opener('Files in ' + (flat ?? items[0].dir), isOpen)}
          <span>{flat ?? name}</span>
          <span className="t-small">{items.length.toLocaleString('en-US')}</span>
        </span>
        {winner(
          ready.length ? ready : items,
          label,
          most.length > 1 ? most.map(([mod, n]) => `${mod}: ${n}`).join('\n') : undefined,
        )}
        <span role="cell" className="v t-small muted" data-hint={rest}>
          {rest}
        </span>
        {giveUp(items)}
      </div>,
      ...(isOpen ? items : []).map((item) => (
        <div
          key={item.file.key}
          role="row"
          className={
            'at-mod f' +
            (flat ? ' near' : '') +
            (item.state === 'Override' ? ' over' : '') +
            todo([item])
          }
        >
          <Status text={item.state} />
          <span role="cell" className="name t-small" data-hint={item.file.path}>
            {item.name}
          </span>
          {winner([item], item.winner?.mod.name ?? '')}
          <span role="cell" className="v t-small muted" data-hint={item.also}>
            {item.also}
          </span>
          <span role="cell" className="z t-num muted">
            {item.winner && bytes(item.winner.bytes)}
          </span>
          {giveUp([item])}
        </div>
      )),
    ]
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
          <Tool
            title={list.shown.length > MOST ? 'Too many files to open at once' : undefined}
            disabled={!!list.query || !live.length || (!every && list.shown.length > MOST)}
            onClick={() => {
              setOpen(new Set(every ? [] : live))
              if (!every) setClosed(new Set())
            }}
          >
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
        role="table"
        aria-label="Files in conflict"
        className="at-sheet table at-mods at-files"
        style={list.style}
      >
        {list.head}
        {kinds.map(({ name, own, flat }) => {
          if (flat) return folder(own[0], name)
          const inside = own.flatMap((folder) => folder.items)
          const isOpen = !!list.query || !closed.has(name)
          return [
            <div
              key={name}
              role="row"
              className={'at-mod kind' + todo(inside)}
              onClick={() => setClosed(flip(closed, name))}
            >
              <Status text={tally(inside)} />
              <span role="cell" className="path">
                {opener(name, isOpen)}
                <span>{name}</span>
                <span className="t-small">{inside.length.toLocaleString('en-US')}</span>
              </span>
            </div>,
            ...(isOpen ? own.flatMap((item) => folder(item)) : []),
          ]
        })}
        {!list.shown.length && (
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
