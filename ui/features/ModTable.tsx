import { useState, useRef, useMemo } from 'react'
import {
  ArrowUp,
  ArrowDown,
  Check,
  ChevronDown,
  CloudSun,
  Flame,
  GripVertical,
  Headphones,
  LayoutPanelLeft,
  Mountain,
  Plus,
  Search,
  SlidersHorizontal,
  Swords,
  TentTree,
  Trees,
  X,
} from 'lucide-react'
import type { Row, Variant } from '../types'
import { move, pin } from './order'
import type { Counts, Relations } from './policy'

const glyphs = {
  Weather: CloudSun,
  Environment: Trees,
  Lighting: Flame,
  Textures: Mountain,
  Audio: Headphones,
  Interface: LayoutPanelLeft,
  Gameplay: TentTree,
  Weapons: Swords,
}
const relations = { overwritten: 'Overwritten', overwrites: 'Overwrites', both: 'Both ways' }
const compact = new Intl.NumberFormat('en', { notation: 'compact' })
type Filter = 'all' | 'enabled' | 'disabled' | 'available' | 'added'
type Props = {
  // Adds a conflict column and lets rows be selected by mod family.
  conflicts?: {
    counts: Counts
    related?: Relations
    selected: string | undefined
    select: (modId: string) => void
  }
  inspect?: (item: Variant) => void
  library: boolean
  variants: Variant[]
  rows: Row[]
  change: (rows: Row[], message: string) => void
  openLibrary: () => void
  hasProfile: boolean
}

export function ModTable({
  conflicts,
  inspect,
  library,
  variants,
  rows,
  change,
  openLibrary,
  hasProfile,
}: Props) {
  const [query, setQuery] = useState('')
  const [filter, setFilter] = useState<Filter>('all')
  const [drag, setDrag] = useState<number | null>(null)
  const [over, setOver] = useState<number | null>(null)
  const [choices, setChoices] = useState<Record<string, string>>({})
  const table = useRef<HTMLTableElement>(null)
  const { byId, families } = useMemo(() => {
    const byId = new Map<string, Variant>()
    const families = new Map<string, Variant[]>()
    for (const item of variants) {
      byId.set(item.id, item)
      if (!families.has(item.modId)) families.set(item.modId, [])
      families.get(item.modId)!.push(item)
    }
    return { byId, families }
  }, [variants])
  const find = (id: string) => byId.get(id)!
  const byFamily = new Map(rows.map((row, i) => [find(row.variantId).modId, i]))
  const ordered = library
    ? Array.from(families, ([modId, versions]) => {
        const i = byFamily.get(modId) ?? -1
        const variant = i >= 0 ? find(rows[i].variantId) : (byId.get(choices[modId]) ?? versions[0])
        return { variant, i }
      })
    : rows.map((row, i) => ({ variant: find(row.variantId), i }))
  const visible = ordered.filter(({ variant: v, i }) => {
    const matches = [v.name, v.author, v.category, v.version].some((s) =>
      s.toLowerCase().includes(query.trim().toLowerCase()),
    )
    return (
      matches &&
      (filter === 'all' ||
        (filter === 'enabled' && rows[i].enabled) ||
        (filter === 'disabled' && !rows[i].enabled) ||
        (filter === 'available' && i < 0) ||
        (filter === 'added' && i >= 0))
    )
  })
  const canMove = !library && filter === 'all' && !query.trim()
  const reorder = (i: number, to: number) => {
    const next = move(rows, i, to)
    if (!canMove || next === rows) return
    const id = rows[i].variantId
    change(next, find(id).name + ' moved to position ' + (to + 1) + ' of ' + rows.length)
    requestAnimationFrame(() => {
      const moved = table.current?.rows[to + 1]
      moved?.querySelector<HTMLButtonElement>('.grip')?.focus()
      // Focusing alone does not scroll to a row that never lost focus.
      moved?.scrollIntoView?.({ block: 'nearest' })
    })
  }
  function destination(x: number, y: number) {
    const tr = document.elementFromPoint(x, y)?.closest('tbody tr')
    if (!(tr instanceof HTMLTableRowElement) || !table.current?.contains(tr)) return null
    return tr.sectionRowIndex
  }
  function stopDrag() {
    setOver(null)
    setDrag(null)
  }
  const clear = () => {
    setQuery('')
    setFilter('all')
  }
  const priorityHead = (
    <th className="priority-col" title="Later rows have higher priority">
      {conflicts ? 'Priority' : '#'}
    </th>
  )
  if (!library && !rows.length)
    return (
      <div className="empty">
        <h2>No mods in this profile</h2>
        <button className="primary" onClick={openLibrary}>
          <Plus /> Add from library
        </button>
      </div>
    )
  return (
    <>
      <div className="toolbar">
        <label className="search">
          <Search />
          <input
            type="search"
            value={query}
            placeholder={library ? 'Search library…' : 'Search mods…'}
            aria-label="Search mods"
            onChange={(e) => setQuery(e.currentTarget.value)}
          />
        </label>
        <label className="filter">
          <SlidersHorizontal />
          <select
            value={filter}
            aria-label="Filter mods"
            onChange={(e) => setFilter(e.currentTarget.value as Filter)}
          >
            <option value="all">All mods</option>
            {library ? (
              <>
                <option value="added">In profile</option>
                <option value="available">Available</option>
              </>
            ) : (
              <>
                <option value="enabled">Enabled</option>
                <option value="disabled">Disabled</option>
              </>
            )}
          </select>
          <ChevronDown />
        </label>
        <span className="faint count">
          {visible.length} of {ordered.length}
        </span>
        {!library && (
          <button className="primary right" onClick={openLibrary}>
            <Plus /> Add mods
          </button>
        )}
      </div>
      {!library && !canMove && (
        <div className="hint">
          Clear search and filters to change priority. <button onClick={clear}>Clear</button>
        </div>
      )}
      {!visible.length ? (
        <div className="empty">
          <h2>No matching mods</h2>
          <button onClick={clear}>Clear filters</button>
        </div>
      ) : (
        <div className="table-frame">
          <table ref={table} className={library ? 'catalogue' : 'mod-table'}>
            <thead>
              <tr>
                {!library && (
                  <>
                    <th className="drag-col" aria-label="Reorder" />
                    <th className="check-col" aria-label="Enabled" />
                    {!conflicts && priorityHead}
                  </>
                )}
                <th>Mod name</th>
                {conflicts && <th className="conflicts-col">Conflicts</th>}
                <th className="category">Category</th>
                <th className="version">Version</th>
                {conflicts && priorityHead}
                <th className="controls" aria-label="Actions" />
              </tr>
            </thead>
            <tbody>
              {visible.map(({ variant: v, i }) => {
                const versions = families.get(v.modId)!
                const category = Object.hasOwn(glyphs, v.category)
                  ? (v.category as keyof typeof glyphs)
                  : undefined
                const Icon = category ? glyphs[category] : Mountain
                const selected = conflicts?.selected === v.modId
                const relation = conflicts?.related?.get(v.id)
                const stats = conflicts?.counts.get(v.id)
                const priority = <td className="number">{String(i + 1).padStart(2, '0')}</td>
                return (
                  <tr
                    key={v.modId}
                    className={
                      (!library && !rows[i].enabled ? 'muted ' : '') +
                      (selected ? 'selected ' : relation ? relation + ' ' : '') +
                      (over === i ? (drag! < i ? 'below' : 'above') : '')
                    }
                    onClick={
                      conflicts &&
                      ((e) => {
                        const target = e.target as Element
                        if (!target.closest('button:not(.inspect), input, label'))
                          conflicts.select(v.modId)
                      })
                    }
                  >
                    {!library && (
                      <>
                        <td>
                          <button
                            className="icon grip"
                            aria-label={'Move ' + v.name}
                            title="Drag, or use Alt with ↑, ↓, Home or End"
                            disabled={!canMove}
                            onPointerDown={(e) => {
                              if (e.button !== 0 || !e.isPrimary || !canMove) return
                              e.currentTarget.focus({ preventScroll: true })
                              e.currentTarget.setPointerCapture(e.pointerId)
                              setDrag(i)
                            }}
                            onPointerMove={(e) => {
                              if (drag !== i || !e.currentTarget.hasPointerCapture(e.pointerId))
                                return
                              const scroller = table.current?.closest(
                                conflicts ? '.table-frame' : 'main',
                              )
                              if (scroller) {
                                const bounds = scroller.getBoundingClientRect()
                                if (e.clientY < bounds.top + 26) scroller.scrollBy(0, -12)
                                if (e.clientY > bounds.bottom - 26) scroller.scrollBy(0, 12)
                              }
                              const to = destination(e.clientX, e.clientY)
                              setOver(to === i ? null : to)
                            }}
                            onPointerUp={(e) => {
                              if (drag !== i || !e.currentTarget.hasPointerCapture(e.pointerId))
                                return
                              const to = destination(e.clientX, e.clientY)
                              stopDrag()
                              if (to !== null) reorder(i, to)
                            }}
                            onLostPointerCapture={stopDrag}
                            onPointerCancel={stopDrag}
                            onKeyDown={(e) => {
                              if (e.key === 'Escape') {
                                stopDrag()
                                return
                              }
                              const moves: Record<string, number> = {
                                ArrowUp: i - 1,
                                ArrowDown: i + 1,
                                Home: 0,
                                End: rows.length - 1,
                              }
                              if (e.altKey && e.key in moves) {
                                e.preventDefault()
                                reorder(i, moves[e.key])
                              }
                            }}
                          >
                            <GripVertical />
                          </button>
                        </td>
                        <td>
                          <input
                            type="checkbox"
                            checked={rows[i].enabled}
                            aria-label={'Enable ' + v.name}
                            onChange={() =>
                              change(
                                rows.map((r, n) => (n === i ? { ...r, enabled: !r.enabled } : r)),
                                v.name + (rows[i].enabled ? ' disabled' : ' enabled'),
                              )
                            }
                          />
                        </td>
                        {!conflicts && priority}
                      </>
                    )}
                    <td>
                      <div className="mod-name">
                        <span className={'tile ' + (category ?? '')}>
                          <Icon />
                        </span>
                        <span>
                          {conflicts ? (
                            <button className="inspect" aria-pressed={selected} title={v.name}>
                              {v.name}
                            </button>
                          ) : inspect && v.archive ? (
                            <button
                              className="inspect"
                              title="Inspect archive and versions"
                              onClick={() => inspect(v)}
                            >
                              {v.name}
                            </button>
                          ) : (
                            <b>{v.name}</b>
                          )}
                          <small>
                            {v.author}
                            {library && v.archive ? ' · ' + v.archive.fileCount + ' files' : ''}
                          </small>
                        </span>
                      </div>
                    </td>
                    {conflicts && (
                      <td
                        className="conflicts-col"
                        title={stats && `Files won: ${stats.wins}, lost: ${stats.losses}`}
                      >
                        {relation ? (
                          <em>{relations[relation]}</em>
                        ) : (
                          <>
                            {!!stats?.wins && (
                              <span className="won">{compact.format(stats.wins)} won </span>
                            )}
                            {!!stats?.losses && (
                              <span className="lost">{compact.format(stats.losses)} lost</span>
                            )}
                          </>
                        )}
                      </td>
                    )}
                    <td className="category">{v.category}</td>
                    <td className="version" title={v.version}>
                      {versions.length === 1 ? (
                        v.version
                      ) : (
                        <label className="version-select">
                          <select
                            value={v.id}
                            aria-label={'Version of ' + v.name}
                            onChange={(e) => {
                              const id = e.currentTarget.value
                              if (i >= 0)
                                change(pin(rows, v.id, id), v.name + ' version ' + find(id).version)
                              else setChoices({ ...choices, [v.modId]: id })
                            }}
                          >
                            {versions.map((x) => (
                              <option key={x.id} value={x.id}>
                                {x.version}
                              </option>
                            ))}
                          </select>
                          <ChevronDown />
                        </label>
                      )}
                    </td>
                    {conflicts && priority}
                    <td className="controls">
                      {library ? (
                        i >= 0 ? (
                          <span className="added">
                            <Check /> In profile
                          </span>
                        ) : (
                          <button
                            disabled={!hasProfile}
                            aria-label={'Add ' + v.name}
                            onClick={() =>
                              change(
                                [...rows, { variantId: v.id, enabled: true }],
                                v.name + ' added',
                              )
                            }
                          >
                            <Plus /> Add
                          </button>
                        )
                      ) : (
                        <div className="actions">
                          <button
                            className="icon"
                            disabled={!canMove || i === 0}
                            aria-label={'Move up ' + v.name}
                            title="Move up"
                            onClick={() => reorder(i, i - 1)}
                          >
                            <ArrowUp />
                          </button>
                          <button
                            className="icon"
                            disabled={!canMove || i === rows.length - 1}
                            aria-label={'Move down ' + v.name}
                            title="Move down"
                            onClick={() => reorder(i, i + 1)}
                          >
                            <ArrowDown />
                          </button>
                          <button
                            className="icon remove"
                            aria-label={'Remove ' + v.name}
                            title="Remove from profile"
                            onClick={() =>
                              change(
                                rows.filter((_, n) => n !== i),
                                v.name + ' removed from this draft',
                              )
                            }
                          >
                            <X />
                          </button>
                        </div>
                      )}
                    </td>
                  </tr>
                )
              })}
            </tbody>
          </table>
        </div>
      )}
    </>
  )
}
