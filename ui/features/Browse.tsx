import { useCallback, useEffect, useMemo, useRef, useState, type KeyboardEvent } from 'react'
import { Arrow, Icon } from '../icons'
import type { NexusMod, Sort } from '../nexus'
import type { Action, Bookmark, Row, Variant } from '../types'
import { active, ask, blank, BrowseFilters, date, type Filters } from './BrowseFilters'
import { BrowseMod, idleOf, mark, newestOf, ownFiles } from './BrowseMod'
import { BrowseCollections } from './BrowseCollections'
import { Dialog, Menu, type MenuAt } from './Dialog'
import { Quick } from './Downloads'
import { Empty } from './Empty'
import { failure, type Failure } from './failure'
import { pageId, plain, short } from './format'
import type { Nexus } from './nexus'
import { hint } from './Hint'
import { useKept } from '../kept'
import { count } from './words'

const SORTS: [Sort, string][] = [
  ['createdAt', 'Date published'],
  ['endorsements', 'Endorsements'],
  ['downloads', 'Downloads'],
  ['uniqueDownloads', 'Unique downloads'],
  ['updatedAt', 'Last updated'],
  ['name', 'Mod name'],
  ['size', 'File size'],
  ['lastComment', 'Last comment'],
  ['random', 'Surprise'],
]
const VIEWS: [string, Sort, string][] = [
  ['Trending', 'endorsements', '7'],
  ['Popular', 'downloads', ''],
  ['New', 'createdAt', ''],
]
const seed = () => Math.floor(Math.random() * 2 ** 31)
type Found = { mods: NexusMod[]; total: number }

/** Skyrim Special Edition on Nexus Mods. It stays as it is while another page is open. */
export function Browse({
  hidden,
  at,
  nexus,
  variants,
  rows,
  links,
  openLink,
  perform,
  settings,
  collections,
}: {
  hidden: boolean
  /** The number of the mod that another screen wants to show here, or `collections`. */
  at: string | undefined
  nexus: Nexus
  variants: Variant[]
  /** The mods of the open profile. */
  rows: Row[]
  links: Bookmark[]
  openLink?: (id: string) => Promise<void>
  perform: (action: Action) => Promise<unknown>
  /** Opens Settings. */
  settings: () => void
  /** What Browse needs for collections. */
  collections?: Omit<
    Parameters<typeof BrowseCollections>[0],
    'hidden' | 'nexus' | 'kinds' | 'settings'
  >
}) {
  const { api, adult } = nexus
  const [kind, setKind] = useKept('browse', 'Mods')
  const [text, setText] = useState('')
  const [filters, setFilters] = useState<Filters>({ ...blank, dates: '7' })
  const [sort, setSort] = useState({ by: 'endorsements' as Sort, up: false, seed: 0 })
  const [filtering, setFiltering] = useState(false)
  const [width, setWidth] = useState(42)
  const [found, setFound] = useState<Found>()
  const [failed, setFailed] = useState<Failure>()
  const [loading, setLoading] = useState(false)
  const [tries, setTries] = useState(0)
  const [listing, setListing] = useState(false)
  const [platforms, setPlatforms] = useState<MenuAt>()
  /** The mod that was picked, which a link can do for one that is not in the list. */
  const [picked, setPicked] = useState<{ id: number; linked: boolean }>()
  useEffect(() => {
    if (at) setKind(at === 'collections' ? 'Collections' : 'Mods')
    if (at && at !== 'collections') setPicked({ id: Number(at), linked: true })
  }, [at])
  const list = useRef<HTMLDivElement>(null)
  const filterButton = useRef<HTMLButtonElement>(null)
  const own = useMemo(() => ownFiles(variants), [variants])
  const idle = useMemo(() => idleOf(own, rows, variants), [own, rows, variants])
  const newest = useMemo(
    () => newestOf(nexus.sources, nexus.runtime, nexus.right),
    [nexus.sources, nexus.runtime, nexus.right],
  )

  // An import must not change the list unless it depends on the library.
  const missing = filters.missing ? [...own.keys()].join() : ''
  const query = useMemo(() => {
    const { by, up, seed } = sort
    return ask(filters, { text, sort: by, up, seed }, [...own.keys()], adult)
  }, [filters, text, sort, missing, tries, adult])
  const wanted = useRef(query)
  wanted.current = query
  const first = useRef(true)
  useEffect(() => {
    if (!api) return
    const load = () =>
      api.mods(query).then(
        (found) => {
          if (wanted.current !== query) return
          setFound(found)
          setFailed(undefined)
          setLoading(false)
          setPicked((old) =>
            old && (old.linked || found.mods.some((mod) => mod.modId === old.id)) ? old : undefined,
          )
          list.current?.scrollTo?.(0, 0)
        },
        (err) => {
          if (wanted.current !== query) return
          setFailed(failure(err))
          setFound(undefined)
          setLoading(false)
        },
      )
    setLoading(true)
    // Typing would otherwise ask for every letter.
    const timer = setTimeout(load, first.current ? 0 : 350)
    first.current = false
    return () => clearTimeout(timer)
  }, [api, query])
  const again = useCallback(() => setTries((n) => n + 1), [])
  const offline = failed?.code === 'OFFLINE' && !found
  useEffect(() => {
    if (!offline) return
    window.addEventListener('online', again)
    return () => window.removeEventListener('online', again)
  }, [offline, again])

  function more() {
    if (!api || !found || loading || found.mods.length >= found.total) return
    setLoading(true)
    setFailed(undefined)
    api.mods({ ...query, offset: found.mods.length }).then(
      (next) => {
        if (wanted.current !== query) return
        // A mod can move to the next page in the meantime.
        const known = new Set(found.mods.map((mod) => mod.modId))
        const fresh = next.mods.filter((mod) => !known.has(mod.modId))
        const mods = [...found.mods, ...fresh]
        setFound({ mods, total: fresh.length ? next.total : mods.length })
        setLoading(false)
      },
      (err) => {
        if (wanted.current !== query) return
        setFailed(failure(err))
        setLoading(false)
      },
    )
  }

  if (!api) return hidden ? null : <Empty text="Open the desktop app to browse Nexus Mods." />
  const { sites } = nexus
  const kinds = (
    <>
      {sites.list.length > 0 && (
        <button
          className="at-tool t-small platform"
          aria-haspopup="menu"
          aria-expanded={!!platforms}
          onClick={(e) => setPlatforms(platforms ? undefined : { anchor: e.currentTarget })}
        >
          Nexus Mods
          <Arrow />
        </button>
      )}
      {platforms && (
        <Menu
          at={platforms}
          label="Platform"
          items={[
            { label: 'Nexus Mods', checked: true, go: () => undefined },
            ...sites.list.map(({ host, name }) => ({
              label: name,
              checked: false,
              go: () => void sites.open(host),
            })),
          ]}
          close={() => setPlatforms(undefined)}
        />
      )}
      {collections && (
        <div className="tabs" role="group" aria-label="Browse">
          {['Mods', 'Collections'].map((name) => (
            <button
              key={name}
              className="at-tool t-small"
              aria-pressed={kind === name}
              onClick={() => setKind(name)}
            >
              {name}
            </button>
          ))}
        </div>
      )}
    </>
  )
  if (collections && kind === 'Collections')
    return <BrowseCollections {...{ hidden, nexus, kinds, settings }} {...collections} />
  const saved = links.length > 0 && (
    <button className="at-tool t-small filter" onClick={() => setListing(true)}>
      Saved links
    </button>
  )
  const mods = found?.mods ?? []
  const open = picked?.id ?? mods[0]?.modId
  const inList = mods.some((mod) => mod.modId === open)
  const change = (next: Partial<Filters>) => setFilters((old) => ({ ...old, ...next }))
  const chips = active(filters, adult)
  const dates = ['createdAt', 'updatedAt', 'lastComment'].includes(sort.by)
  const direction =
    sort.by === 'name'
      ? ['Z to A', 'A to Z']
      : dates
        ? ['Newest first', 'Oldest first']
        : ['Highest first', 'Lowest first']
  function type(next: string) {
    const id = pageId(next)
    setText(id ? '' : next)
    if (id) setPicked({ id, linked: true })
    else setPicked((old) => old && { ...old, linked: false })
  }
  function keys(e: KeyboardEvent<HTMLElement>) {
    const hits = [...e.currentTarget.querySelectorAll<HTMLElement>('.hit')]
    const at = hits.indexOf(document.activeElement as HTMLElement)
    const to = { ArrowDown: at + 1, ArrowUp: at - 1, Home: 0, End: hits.length - 1 }[e.key]
    if (at < 0 || to === undefined) return
    e.preventDefault()
    if (!hits[to]) return
    hits[to].focus()
    setPicked({ id: mods[to].modId, linked: false })
  }
  const resize = (to: number) => setWidth(Math.round(Math.max(30, Math.min(60, to))))
  return (
    <div className="at-lib at-browse" hidden={hidden}>
      {offline ? (
        <Empty text={failed.message}>
          <button className="at-btn t-strong primary" disabled={loading} onClick={again}>
            Try again
          </button>
          {saved}
        </Empty>
      ) : (
        <div className="at-nxs">
          <div className="at-nxbar">
            {kinds}
            <span className="count t-small muted" role="status">
              {found && count(found.total, 'result')}
            </span>
            <label className="find">
              <Icon name="search" />
              <input
                className="t-small"
                type="search"
                placeholder="Search or paste a link"
                aria-label="Search Nexus Mods, or paste a link to a mod"
                spellCheck={false}
                value={text}
                onChange={(e) => type(e.currentTarget.value)}
              />
            </label>
            {saved}
            <button
              ref={filterButton}
              className="at-tool t-small filter"
              aria-expanded={filtering}
              onClick={() => setFiltering(!filtering)}
            >
              Filters
            </button>
            <div className="order">
              <select
                className="by t-small"
                aria-label="Sort by"
                value={sort.by}
                onChange={(e) => {
                  const by = e.currentTarget.value as Sort
                  setSort({ by, up: by === 'name', seed: seed() })
                }}
              >
                {SORTS.map(([value, label]) => (
                  <option key={value} value={value}>
                    {label}
                  </option>
                ))}
              </select>
              {sort.by !== 'random' && (
                <button
                  className={'dir' + (sort.up ? ' up' : '')}
                  aria-label={direction[Number(sort.up)]}
                  data-hint={direction[Number(sort.up)]}
                  onClick={() => setSort({ ...sort, up: !sort.up })}
                >
                  <Arrow />
                </button>
              )}
            </div>
          </div>
          <div className="second">
            <div className="tabs" role="group" aria-label="View">
              {VIEWS.map(([label, by, days]) => (
                <button
                  key={label}
                  className="at-tool t-small"
                  aria-pressed={sort.by === by && !sort.up && filters.dates === days}
                  onClick={() => {
                    setSort({ by, up: false, seed: 0 })
                    change({ dates: days })
                    setPicked(undefined)
                  }}
                >
                  {label}
                </button>
              ))}
            </div>
            {chips.length > 0 && (
              <div className="chips">
                {chips.map(([label, without]) => (
                  <button
                    key={label}
                    className="chip t-small"
                    aria-label={'Remove ' + label}
                    onClick={() => {
                      change(without)
                      filterButton.current?.focus()
                    }}
                  >
                    <span>{label}</span>
                    <Icon name="cross" />
                  </button>
                ))}
                {chips.length > 1 && (
                  <button
                    className="at-tool t-small"
                    onClick={() => {
                      setFilters(blank)
                      filterButton.current?.focus()
                    }}
                  >
                    Clear all
                  </button>
                )}
              </div>
            )}
          </div>
          <div
            className={'split' + (filtering ? ' filtering' : '')}
            style={{ '--list': width + '%' } as React.CSSProperties}
          >
            {filtering && (
              <BrowseFilters
                api={api}
                adult={adult}
                filters={filters}
                change={change}
                close={() => {
                  setFiltering(false)
                  filterButton.current?.focus()
                }}
              />
            )}
            <div
              ref={list}
              className="at-hits"
              role="group"
              aria-label="Mods"
              aria-busy={loading}
              onKeyDown={keys}
              onScroll={(e) => {
                const { scrollHeight, scrollTop, clientHeight } = e.currentTarget
                if (!failed && scrollHeight - scrollTop - clientHeight < 600) more()
              }}
            >
              {mods.map((mod, i) => {
                const state = mark(mod, own, newest)
                const picture = mod.thumbnailLargeUrl ?? mod.pictureUrl
                const name = mod.name ?? 'Mod ' + mod.modId
                const summary = plain(mod.summary ?? '').join(' ')
                const added = sort.by === 'createdAt'
                const at = Date.parse((added ? mod.createdAt : mod.updatedAt) ?? '')
                return (
                  <div key={mod.modId} className="one">
                    <button
                      className="hit"
                      aria-pressed={mod.modId === open}
                      tabIndex={mod.modId === open || (!inList && !i) ? 0 : -1}
                      onClick={() => setPicked({ id: mod.modId, linked: false })}
                    >
                      <span className="th">
                        {picture && (
                          <img src={picture} alt="" loading="lazy" referrerPolicy="no-referrer" />
                        )}
                        {state && <span className="tag t-small">{state}</span>}
                      </span>
                      <span className="w">
                        <span className="name t-strong" data-hint={name}>
                          {name}
                        </span>
                        <span className="sum t-small" data-hint={summary}>
                          {summary}
                        </span>
                        <span className="au t-small muted">{mod.author}</span>
                        <span className="nums t-small muted">
                          <span className="num" data-hint={count(mod.downloads ?? 0, 'download')}>
                            <Icon name="downloads" />
                            {short(mod.downloads ?? 0)}
                          </span>
                          <span
                            className="num"
                            data-hint={count(mod.endorsements ?? 0, 'endorsement')}
                          >
                            <Icon name="endorse" />
                            {short(mod.endorsements ?? 0)}
                          </span>
                          <span data-hint={added ? 'Added' : 'Updated'}>{date(at)}</span>
                        </span>
                      </span>
                    </button>
                    <Quick
                      nexus={nexus}
                      id={mod.modId}
                      name={name}
                      mark={state}
                      idle={idle.has(mod.modId)}
                      tabIndex={mod.modId === open ? 0 : -1}
                      before={() => setPicked({ id: mod.modId, linked: false })}
                    />
                  </div>
                )
              })}
              {failed && (
                <div className="end" role="alert">
                  <p className="t-small">{failed.message}</p>
                  <button className="at-use t-small" onClick={found ? more : again}>
                    Try again
                  </button>
                </div>
              )}
              {found && !mods.length && !loading && (
                <p className="end t-small muted">
                  {text.trim() ? `No mods match “${text.trim()}”.` : 'No mods match these filters.'}
                </p>
              )}
            </div>
            <div
              className="edge"
              role="separator"
              tabIndex={0}
              aria-orientation="vertical"
              aria-label="Width of the list"
              aria-valuemin={30}
              aria-valuemax={60}
              aria-valuenow={width}
              onPointerDown={(e) => e.currentTarget.setPointerCapture(e.pointerId)}
              onPointerMove={(e) => {
                if (!e.currentTarget.hasPointerCapture(e.pointerId)) return
                const all = e.currentTarget.parentElement!.getBoundingClientRect()
                const left = list.current!.getBoundingClientRect().left
                resize(((e.clientX - left) / all.width) * 100)
              }}
              onKeyDown={(e) => {
                const by = { ArrowLeft: -2, ArrowRight: 2 }[e.key]
                if (!by) return
                e.preventDefault()
                resize(width + by)
              }}
            />
            {open !== undefined && (
              <BrowseMod
                id={open}
                listed={mods.find((mod) => mod.modId === open)}
                api={api}
                nexus={nexus}
                {...{ own, idle, newest }}
                open={(id) => setPicked({ id, linked: true })}
                settings={settings}
              />
            )}
          </div>
        </div>
      )}
      {listing && links.length > 0 && (
        <Links links={links} open={openLink} perform={perform} close={() => setListing(false)} />
      )}
    </div>
  )
}

/** Links that earlier versions of Atrium saved. */
function Links({
  links,
  open,
  perform,
  close,
}: {
  links: Bookmark[]
  open?: (id: string) => Promise<void>
  perform: (action: Action) => Promise<unknown>
  close: () => void
}) {
  const [error, setError] = useState('')
  const attempt = (task: Promise<unknown> | undefined) => {
    setError('')
    void task?.catch((err) => setError(failure(err).message))
  }
  return (
    <Dialog title="Saved links" className="at-prof" close={close}>
      <ul className="at-facts at-saved" aria-label="Saved links">
        {links.map(({ id, title, url }) => (
          <li key={id}>
            <button className="at-link" {...hint(url)} onClick={() => attempt(open?.(id))}>
              <span className="t-strong">{title}</span>
            </button>
            <button
              className="at-tool"
              aria-label={'Remove ' + title}
              {...hint('Remove')}
              onClick={() => attempt(perform({ type: 'unbookmark', id }))}
            >
              <Icon name="cross" />
            </button>
          </li>
        ))}
      </ul>
      {error && (
        <p className="at-fail2 t-small" role="alert">
          {error}
        </p>
      )}
      <footer>
        <button className="at-btn t-strong primary" onClick={close}>
          Done
        </button>
      </footer>
    </Dialog>
  )
}
