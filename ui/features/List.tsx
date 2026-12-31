import {
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type CSSProperties,
  type KeyboardEvent,
  type PointerEvent,
} from 'react'
import { Icon } from '../icons'
import { hint } from './Hint'
import { useKept } from '../kept'

export type Column<T> = {
  label: string
  /** Said by a screen reader when the label is a sign or missing. */
  name?: string
  tip?: string
  /** Makes the column sortable. Rows without a value come last. */
  value?: (item: T) => string | number | undefined
  /** Puts the search field here, with this name. */
  find?: string
  /** What the search says while it is empty, if it finds more than one would think. */
  ask?: string
  /** The list is in this order until another column is pressed. */
  home?: boolean
  /** Can be made wider at its left edge; a number is the least it needs. */
  grow?: boolean | number
}

const collator = new Intl.Collator('en', { numeric: true, sensitivity: 'base' })
/** Compares two values as a column sorts them. */
export function compare(
  a: string | number | undefined,
  b: string | number | undefined,
  down = false,
) {
  const empty = (value: typeof a) => value === undefined || value === ''
  if (empty(a) || empty(b)) return Number(empty(a)) - Number(empty(b))
  const order =
    typeof a === 'number' && typeof b === 'number' ? a - b : collator.compare(String(a), String(b))
  return down ? -order : order
}

function Arrows() {
  return (
    <svg viewBox="0 0 8 12" width="8" height="12" aria-hidden="true">
      <path
        className="u"
        d="M3.3 1.4a.9.9 0 0 1 1.4 0l2.4 2.7a.6.6 0 0 1-.5 1H1.4a.6.6 0 0 1-.5-1z"
      />
      <path
        className="d"
        d="M3.3 10.6a.9.9 0 0 0 1.4 0l2.4-2.7a.6.6 0 0 0-.5-1H1.4a.6.6 0 0 0-.5 1z"
      />
    </svg>
  )
}

type Sort = { at: number; down: boolean } | null
/** How lists were left, for the next visit of their page. */
export const left = new Map<string, { sort: Sort; top: number }>()

/** The titles of a list: they sort, search and share out the width. None of it changes the data. */
export function useList<T>(
  /** Remembers the widths under this name. */
  name: string,
  columns: Column<T>[],
  items: T[],
  /** What the search looks in. */
  text: (item: T) => string,
  /** Its sorting and its place come back under this name. */
  place?: string,
  /** Something else than the search leaves only a part of them, so there is no place to keep. */
  part = false,
) {
  const [sort, setSort] = useState<Sort>(() => (place && left.get(place)?.sort) || null)
  const [query, setQuery] = useState('')
  const [widths, setWidths] = useKept<Record<number, number>>('columns.' + name, {})
  const drag = useRef<{ x: number; from: number[]; next?: Record<number, number> } | null>(null)
  const home = columns.findIndex((column) => column.home)
  const wanted = query.trim().toLowerCase()
  const shown = useMemo(() => {
    const found = wanted ? items.filter((item) => text(item).toLowerCase().includes(wanted)) : items
    const value = sort && columns[sort.at].value
    if (!value) return sort?.down ? [...found].reverse() : found
    return found
      .map((item) => ({ item, value: value(item) }))
      .sort((a, b) => compare(a.value, b.value, sort.down))
      .map(({ item }) => item)
  }, [items, wanted, sort, columns, text])

  const titles = useRef<HTMLDivElement>(null)
  const box = () => titles.current?.parentElement
  const some = !!wanted || part
  const now = useRef({ place, sort, some })
  now.current = { place, sort, some }
  const back = useRef(false)
  useLayoutEffect(() => {
    // The rows can come later than the page.
    if (back.current || !items.length || !box()) return
    back.current = true
    if (place && !some) box()!.scrollTop = left.get(place)?.top ?? 0
  })
  useLayoutEffect(
    () => () => {
      const { place, sort, some } = now.current
      // A search does not come back, and neither does a place in what it found.
      if (place && back.current && box())
        left.set(place, { sort, top: some ? 0 : box()!.scrollTop })
    },
    [],
  )

  // Up, then down, then back to the real order.
  function press(at: number) {
    const now = sort ?? { at: home, down: false }
    if (now.at !== at) setSort(at === home ? null : { at, down: false })
    else setSort(now.down ? null : { at, down: true })
  }

  /** Moves width between the column at `at` and the one before it. */
  function resize(bar: HTMLElement, at: number, from: number[], by: number) {
    const table = bar.closest<HTMLElement>('.at-mods')!
    const least = (i: number) => (columns[i].grow ? narrowest(i) : 140)
    const [before, own, ...after] = from
    const moved = Math.max(least(at - 1) - before, Math.min(own - least(at), by))
    const next: Record<number, number> = { [at + 1]: own - moved }
    // The column of the names takes whatever is left.
    if (columns[at - 1].grow) next[at] = before + moved
    // One that shares the rest with the names would take a part of it.
    else
      after.forEach((width, i) => {
        if (width && columns[at + 1 + i].grow) next[at + 2 + i] = width
      })
    for (const [i, width] of Object.entries(next)) table.style.setProperty('--w' + i, width + 'px')
    bar.setAttribute('aria-valuenow', String(Math.round(own - moved)))
    return next
  }
  const narrowest = (i: number) => Math.max(44, Number(columns[i].grow))
  const sizes = (bar: HTMLElement) => {
    const cell = bar.parentElement!
    const cells = [...cell.parentElement!.children] as HTMLElement[]
    return cells.slice(cells.indexOf(cell) - 1).map((cell) => cell.offsetWidth)
  }
  function divider(at: number, label: string) {
    return (
      <i
        className="at-grow"
        role="separator"
        aria-orientation="vertical"
        aria-label={'Resize ' + label}
        aria-valuemin={narrowest(at)}
        aria-valuenow={widths[at + 1] ?? narrowest(at)}
        tabIndex={0}
        onFocus={(e) =>
          e.currentTarget.setAttribute('aria-valuenow', String(sizes(e.currentTarget)[1]))
        }
        onPointerDown={(e: PointerEvent<HTMLElement>) => {
          if (e.button !== 0) return
          drag.current = { x: e.clientX, from: sizes(e.currentTarget) }
          e.currentTarget.setPointerCapture(e.pointerId)
          e.currentTarget.classList.add('on')
        }}
        onPointerMove={(e: PointerEvent<HTMLElement>) => {
          const start = drag.current
          if (start) start.next = resize(e.currentTarget, at, start.from, e.clientX - start.x)
        }}
        onLostPointerCapture={(e) => {
          e.currentTarget.classList.remove('on')
          if (drag.current?.next) setWidths({ ...widths, ...drag.current.next })
          drag.current = null
        }}
        onKeyDown={(e: KeyboardEvent<HTMLElement>) => {
          const by = { ArrowLeft: -8, ArrowRight: 8 }[e.key]
          if (!by) return
          e.preventDefault()
          setWidths({ ...widths, ...resize(e.currentTarget, at, sizes(e.currentTarget), by) })
        }}
        onDoubleClick={(e) => {
          const table = e.currentTarget.closest<HTMLElement>('.at-mods')!
          columns.forEach((_, i) => table.style.removeProperty('--w' + (i + 1)))
          setWidths({})
        }}
      />
    )
  }

  const head = (
    <div ref={titles} role="row" className="at-mod-head t-small">
      {columns.map((column, i) => {
        const { label } = column
        const now = sort ? sort.at === i : column.home
        const direction = !now ? 'none' : sort?.down ? 'descending' : 'ascending'
        const button = (column.value || column.home) && (
          <button
            className="at-sort"
            {...hint(column.tip ?? 'Sort by ' + label.toLowerCase())}
            onClick={() => press(i)}
          >
            <b>{label}</b>
            <Arrows />
          </button>
        )
        return (
          <span
            key={i}
            role="columnheader"
            aria-label={column.name}
            aria-sort={button ? direction : undefined}
          >
            {column.grow && divider(i, label)}
            {column.find ? (
              <div className="at-find">
                {button}
                <label>
                  <Icon name="search" />
                  <input
                    className="t-small"
                    type="search"
                    placeholder={column.ask ?? 'Search'}
                    aria-label={column.find}
                    spellCheck={false}
                    value={query}
                    onChange={(e) => setQuery(e.currentTarget.value)}
                    onKeyDown={(e) => {
                      if (e.key !== 'Escape' || !query) return
                      e.stopPropagation()
                      setQuery('')
                    }}
                  />
                </label>
              </div>
            ) : (
              (button ?? label)
            )}
          </span>
        )
      })}
    </div>
  )
  const style = Object.fromEntries(
    Object.entries(widths).map(([i, width]) => ['--w' + i, width + 'px']),
  ) as CSSProperties
  return { head, shown, style, query: wanted, setQuery, sorted: sort !== null }
}
