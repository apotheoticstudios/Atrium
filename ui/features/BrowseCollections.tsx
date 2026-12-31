import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type KeyboardEvent,
  type ReactNode,
} from 'react'
import type {
  CollectionsApi,
  NexusSet,
  SetDetails,
  SetFacets,
  SetQuery,
  SetSort,
} from '../collections'
import { Arrow, Icon } from '../icons'
import { Adult, date } from './BrowseFilters'
import { isLive, setOf, type Shelf } from './collect'
import { Empty } from './Empty'
import { failure, type Failure } from './failure'
import { bytes, plain, short } from './format'
import { hint } from './Hint'
import { mismatch } from './InstallCollection'
import { plain as words } from './loot'
import type { Nexus } from './nexus'
import { listed, ModTable } from './ModTable'
import { count } from './words'
import type { Variant } from '../types'

const SORTS: [SetSort, string][] = [
  ['endorsements', 'Endorsements'],
  ['downloads', 'Downloads'],
  ['rating', 'Rating'],
  ['updatedAt', 'Last updated'],
  ['createdAt', 'Date published'],
]
type Filters = { categories: string[]; version: string; adult: 'show' | 'hide' | 'only' }
const blank: Filters = { categories: [], version: '', adult: 'show' }
const ADULT: [Filters['adult'], string][] = [
  ['show', 'Show'],
  ['hide', 'Hide'],
  ['only', 'Show only'],
]
/** A version of Skyrim without its fourth number, which is always 0. */
const game = (version: string) => version.replace(/^(\d+\.\d+\.\d+)\.0$/, '$1')
/** The paragraphs of a Markdown text, which can have HTML in it. */
export const described = (markdown: string) =>
  plain(
    words(
      markdown
        .replace(/!\[[^\]]*\]\([^)]*\)/g, '')
        .replace(/^\s*(?:#{1,6}|>)\s*/gm, '')
        .replace(/^\s*(?:[-*_]\s*){3,}$/gm, '')
        .replace(/^\s*[-*+]\s+/gm, '• ')
        // Whatever makes words bold, and breaks a line.
        .replace(/(?<!\\)\*+|\\$/gm, ''),
    ),
  )
type Found = { sets: NexusSet[]; total: number }

/** The collections on Nexus Mods, laid out like the mods in Browse. */
export function BrowseCollections({
  hidden,
  api,
  shelf,
  nexus,
  runtime,
  variants,
  kinds,
  show,
  settings,
}: {
  hidden: boolean
  api: CollectionsApi
  shelf: Shelf
  nexus: Nexus
  /** The version of Skyrim here. */
  runtime: string | null | undefined
  variants: Variant[]
  /** The switch between mods and collections. */
  kinds: ReactNode
  /** Opens the collections in the library. */
  show: () => void
  settings: () => void
}) {
  const { adult } = nexus
  const [text, setText] = useState('')
  const [filters, setFilters] = useState(blank)
  const [sort, setSort] = useState({ by: 'endorsements' as SetSort, up: false })
  const [filtering, setFiltering] = useState(false)
  const [width, setWidth] = useState(42)
  const [found, setFound] = useState<Found>()
  const [failed, setFailed] = useState<Failure>()
  const [loading, setLoading] = useState(false)
  const [tries, setTries] = useState(0)
  /** The one that was picked, which a link can do for one that is not in the list. */
  const [picked, setPicked] = useState<{ slug: string; revision: number | null }>()
  const list = useRef<HTMLDivElement>(null)
  const filterButton = useRef<HTMLButtonElement>(null)

  const query = useMemo(
    (): SetQuery => ({
      ...{ text, sort: sort.by, up: sort.up, offset: 0 },
      ...{ categories: filters.categories, version: filters.version },
      adult: adult ? { hide: false, show: null, only: true }[filters.adult] : false,
    }),
    [filters, text, sort, tries, adult],
  )
  const wanted = useRef(query)
  wanted.current = query
  const first = useRef(true)
  useEffect(() => {
    const load = () =>
      api.search(query).then(
        (found) => {
          if (wanted.current !== query) return
          setFound(found)
          setFailed(undefined)
          setLoading(false)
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
    if (!found || loading || found.sets.length >= found.total) return
    setLoading(true)
    setFailed(undefined)
    api.search({ ...query, offset: found.sets.length }).then(
      (next) => {
        if (wanted.current !== query) return
        // One can move to the next page in the meantime.
        const known = new Set(found.sets.map((set) => set.slug))
        const fresh = next.sets.filter((set) => !known.has(set.slug))
        const sets = [...found.sets, ...fresh]
        setFound({ sets, total: fresh.length ? next.total : sets.length })
        setLoading(false)
      },
      (err) => {
        if (wanted.current !== query) return
        setFailed(failure(err))
        setLoading(false)
      },
    )
  }

  const sets = found?.sets ?? []
  const open = picked ?? (sets[0] && { slug: sets[0].slug, revision: null })
  const inList = sets.some((set) => set.slug === open?.slug)
  const change = (next: Partial<Filters>) => {
    setPicked(undefined)
    setFilters((old) => ({ ...old, ...next }))
  }
  const chips: [string, Partial<Filters>][] = [
    ...filters.categories.map((name): [string, Partial<Filters>] => [
      name,
      { categories: filters.categories.filter((other) => other !== name) },
    ]),
    ...(filters.version
      ? [['Skyrim ' + game(filters.version), { version: '' }] as [string, Partial<Filters>]]
      : []),
    ...(adult && filters.adult !== 'show'
      ? ([
          [filters.adult === 'only' ? 'Adult content only' : 'No adult content', { adult: 'show' }],
        ] as [string, Partial<Filters>][])
      : []),
  ]
  const direction = sort.by.endsWith('At')
    ? ['Newest first', 'Oldest first']
    : ['Highest first', 'Lowest first']
  const own = (slug: string) => shelf.list?.find((own) => own.slug?.toLowerCase() === slug)
  function mark({ slug, revision }: NexusSet) {
    const here = own(slug.toLowerCase())
    if (!here) return ''
    // Without its numbers.
    if (isLive(here)) return shelf.state(here).split(',')[0]
    return (here.revision ?? 0) < (revision ?? 0) ? 'Update' : 'In library'
  }
  function type(next: string) {
    const set = setOf(next)
    setText(set ? '' : next)
    setPicked(set)
  }
  function keys(e: KeyboardEvent<HTMLElement>) {
    const hits = [...e.currentTarget.querySelectorAll<HTMLElement>('.hit')]
    const at = hits.indexOf(document.activeElement as HTMLElement)
    const to = { ArrowDown: at + 1, ArrowUp: at - 1, Home: 0, End: hits.length - 1 }[e.key]
    if (at < 0 || to === undefined) return
    e.preventDefault()
    if (!hits[to]) return
    hits[to].focus()
    setPicked({ slug: sets[to].slug, revision: null })
  }
  const resize = (to: number) => setWidth(Math.round(Math.max(30, Math.min(60, to))))
  return (
    <div className="at-lib at-browse" hidden={hidden}>
      {offline ? (
        <Empty text={failed.message}>
          <button className="at-btn t-strong primary" disabled={loading} onClick={again}>
            Try again
          </button>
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
                aria-label="Search collections, or paste a link to one"
                spellCheck={false}
                value={text}
                onChange={(e) => type(e.currentTarget.value)}
              />
            </label>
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
                  setPicked(undefined)
                  setSort({ by: e.currentTarget.value as SetSort, up: false })
                }}
              >
                {SORTS.map(([value, label]) => (
                  <option key={value} value={value}>
                    {label}
                  </option>
                ))}
              </select>
              <button
                className={'dir' + (sort.up ? ' up' : '')}
                aria-label={direction[Number(sort.up)]}
                data-hint={direction[Number(sort.up)]}
                onClick={() => {
                  setPicked(undefined)
                  setSort({ ...sort, up: !sort.up })
                }}
              >
                <Arrow />
              </button>
            </div>
          </div>
          {chips.length > 0 && (
            <div className="second">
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
              </div>
            </div>
          )}
          <div
            className={'split' + (filtering ? ' filtering' : '')}
            style={{ '--list': width + '%' } as React.CSSProperties}
          >
            {filtering && (
              <SetFilters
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
              aria-label="Collections"
              aria-busy={loading}
              onKeyDown={keys}
              onScroll={(e) => {
                const { scrollHeight, scrollTop, clientHeight } = e.currentTarget
                if (!failed && scrollHeight - scrollTop - clientHeight < 600) more()
              }}
            >
              {sets.map((set, i) => {
                const { slug, name, summary, author, thumbnail, rating } = set
                const state = mark(set)
                const said = plain(summary).join(' ')
                const pressed = slug === open?.slug
                const pick = () => setPicked({ slug, revision: null })
                return (
                  <div key={slug} className="one">
                    <button
                      className="hit"
                      aria-pressed={pressed}
                      tabIndex={pressed || (!inList && !i) ? 0 : -1}
                      onClick={pick}
                    >
                      <span className="th">
                        {thumbnail && (
                          <img src={thumbnail} alt="" loading="lazy" referrerPolicy="no-referrer" />
                        )}
                        {set.adult && <Adult what="collection" />}
                        {state && <span className="tag t-small">{state}</span>}
                      </span>
                      <span className="w">
                        <span className="name t-strong" data-hint={name}>
                          {name}
                        </span>
                        <span className="sum t-small" data-hint={said}>
                          {said}
                        </span>
                        <span className="au t-small muted" data-hint={author}>
                          {[author, count(set.mods, 'mod'), bytes(set.bytes)]
                            .filter(Boolean)
                            .join(', ')}
                        </span>
                        <span className="nums t-small muted">
                          <span className="num" data-hint={count(set.downloads, 'download')}>
                            <Icon name="downloads" />
                            {short(set.downloads)}
                          </span>
                          <span className="num" data-hint={count(set.endorsements, 'endorsement')}>
                            <Icon name="endorse" />
                            {short(set.endorsements)}
                          </span>
                          {rating !== null && (
                            <span
                              data-hint={`${count(set.ratings, 'rating')}, ${rating}% are good`}
                            >
                              {rating}%
                            </span>
                          )}
                        </span>
                      </span>
                    </button>
                    {(!state || state === 'Update') && (
                      <button
                        className="at-use t-small"
                        tabIndex={pressed ? 0 : -1}
                        aria-label={`${state || 'Install'} ${name}`}
                        disabled={!set.revision}
                        onClick={() => {
                          pick()
                          shelf.ask({ name, slug, revision: set.revision, own: own(slug) })
                        }}
                      >
                        {state || 'Install'}
                      </button>
                    )}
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
              {loading && !found && <p className="end t-small muted at-late">Asking Nexus Mods</p>}
              {found && !sets.length && !loading && (
                <p className="end t-small muted">
                  {text.trim()
                    ? `No collections match “${text.trim()}”.`
                    : 'No collections match these filters.'}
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
            {open && (
              <Details
                {...{ ...open, api, shelf, adult, runtime, variants, show, settings }}
                known={sets.find((set) => set.slug === open.slug)}
              />
            )}
          </div>
        </div>
      )}
    </div>
  )
}

function SetFilters({
  api,
  adult,
  filters,
  change,
  close,
}: {
  api: CollectionsApi
  adult: boolean
  filters: Filters
  change: (next: Partial<Filters>) => void
  close: () => void
}) {
  const [facets, setFacets] = useState<SetFacets>()
  const [error, setError] = useState('')
  const [tries, setTries] = useState(0)
  useEffect(() => {
    let wanted = true
    setError('')
    api.facets(adult).then(
      (facets) => wanted && setFacets(facets),
      (err) => wanted && setError(failure(err).message),
    )
    return () => {
      wanted = false
    }
  }, [api, adult, tries])
  const { categories, version } = filters
  const names = [...new Set([...Object.keys(facets?.categories ?? {}), ...categories])].sort()
  // Some collections name something that is no version.
  const versions = Object.entries(facets?.versions ?? {})
    .filter(([name]) => /^1\.\d+\.\d+\.\d+$/.test(name))
    .sort(([, a], [, b]) => b - a)
    .map(([name]) => name)
  if (version && !versions.includes(version)) versions.unshift(version)
  const choice = (
    label: string,
    value: string,
    options: [string, string][],
    go: (to: string) => void,
  ) => (
    <label className="f">
      <span className="t-small muted">{label}</span>
      <select className="t-small" value={value} onChange={(e) => go(e.currentTarget.value)}>
        {options.map(([value, text]) => (
          <option key={value} value={value}>
            {text}
          </option>
        ))}
      </select>
    </label>
  )
  return (
    <div
      className="at-filters"
      role="group"
      aria-label="Filters"
      onKeyDown={(e) => {
        if (e.key === 'Escape') close()
      }}
    >
      {error && (
        <div className="f" role="alert">
          <span className="t-small">{error}</span>
          <button className="at-use t-small" onClick={() => setTries(tries + 1)}>
            Try again
          </button>
        </div>
      )}
      <div className="f" role="group" aria-label="Category">
        <span className="t-small muted">Category</span>
        <div className="ticks">
          {names.map((name) => (
            <label key={name} className="tk t-small">
              <input
                type="checkbox"
                checked={categories.includes(name)}
                onChange={(e) =>
                  change({
                    categories: e.currentTarget.checked
                      ? [...categories, name]
                      : categories.filter((other) => other !== name),
                  })
                }
              />
              <span>{name}</span>
            </label>
          ))}
        </div>
      </div>
      {choice(
        'Skyrim version',
        version,
        [['', 'All versions'], ...versions.map((name): [string, string] => [name, game(name)])],
        (version) => change({ version }),
      )}
      {adult &&
        choice('Adult content', filters.adult, ADULT, (adult) =>
          change({ adult: adult as Filters['adult'] }),
        )}
    </div>
  )
}

function Details({
  slug,
  revision,
  known,
  api,
  shelf,
  adult,
  runtime,
  variants,
  show,
  settings,
}: {
  slug: string
  revision: number | null
  /** What the list knows about it, until everything is there. */
  known: NexusSet | undefined
  api: CollectionsApi
  shelf: Shelf
  adult: boolean
  runtime: string | null | undefined
  variants: Variant[]
  show: () => void
  settings: () => void
}) {
  const [found, setFound] = useState<{ key: string; details: SetDetails }>()
  const [error, setError] = useState('')
  const [tries, setTries] = useState(0)
  const [tab, setTab] = useState<'Details' | 'Mods'>('Details')
  const body = useRef<HTMLDivElement>(null)
  const key = [slug, revision].join()
  useEffect(() => {
    let wanted = true
    setError('')
    setTab('Details')
    // The arrow keys go through many of them.
    const timer = setTimeout(
      () =>
        shelf.details(slug, revision).then(
          (details) => wanted && setFound({ key, details }),
          (err) => wanted && setError(failure(err).message),
        ),
      150,
    )
    return () => {
      wanted = false
      clearTimeout(timer)
    }
  }, [key, tries])
  useEffect(() => {
    // Its answer is a promise in newer browsers, which an effect must not return.
    body.current?.scrollTo?.(0, 0)
  }, [key, tab])
  const details = found?.key === key ? found.details : undefined
  const set = details?.set ?? known
  const about = useMemo(() => described(details?.description ?? ''), [details])
  const read = useMemo(() => described(details?.instructions ?? ''), [details])
  const lines = useMemo(() => {
    const files = new Set(
      variants.map(({ archive }) => `${archive?.nexus?.modId}-${archive?.nexus?.fileId}`),
    )
    return listed(details?.mods ?? [], (mod) => files.has(`${mod.modId}-${mod.fileId}`))
  }, [details, variants])
  if (set?.adult && !adult)
    return (
      <section className="at-sheet at-page" aria-label="Collection">
        <div className="body">
          <p className="t-body">
            This collection has adult content, and you have chosen to hide that.
          </p>
          <div>
            <button className="at-use t-small" onClick={settings}>
              Open Settings
            </button>
          </div>
        </div>
      </section>
    )
  const own = shelf.list?.find((own) => own.slug?.toLowerCase() === slug.toLowerCase())
  const name = set?.name ?? 'Collection'
  const install = () => shelf.ask({ name, slug, revision: set!.revision, own })
  const newer = (own?.revision ?? 0) < (set?.revision ?? 0)
  const main = 'at-btn t-strong primary'
  const facts: [string, string | false | undefined][] = set
    ? [
        ['Endorsements', short(set.endorsements)],
        ['Downloads', short(set.downloads)],
        ['Rating', set.rating !== null && `${set.rating}% of ${short(set.ratings)}`],
        ['Mods', set.mods.toLocaleString('en-US')],
        ['Size', set.bytes > 0 && bytes(set.bytes)],
        ['Revision', set.revision?.toLocaleString('en-US')],
        ['Updated', date(Date.parse(set.updatedAt ?? ''))],
        ['Skyrim', set.versions.map(game).join(', ')],
      ]
    : []
  const warning = mismatch(set?.versions ?? [], runtime)
  return (
    <section className="at-sheet at-page" aria-label={name}>
      <div className="hd">
        <div role="tablist" aria-label={name}>
          {(['Details', 'Mods'] as const).map((name) => (
            <button
              key={name}
              className="at-tool t-small"
              role="tab"
              aria-selected={tab === name}
              tabIndex={tab === name ? 0 : -1}
              onClick={() => setTab(name)}
              onKeyDown={(e) => {
                if (e.key !== 'ArrowLeft' && e.key !== 'ArrowRight') return
                e.preventDefault()
                const other = e.currentTarget.nextSibling ?? e.currentTarget.previousSibling
                setTab(name === 'Mods' ? 'Details' : 'Mods')
                ;(other as HTMLElement).focus()
              }}
            >
              {name}
            </button>
          ))}
        </div>
        <button
          className="at-tool t-small site"
          {...hint('Open in the browser')}
          onClick={() =>
            void api
              .open({ type: 'collection', slug })
              .catch((err) => setError(failure(err).message))
          }
        >
          Nexus page
        </button>
        <div className="get">
          {own && isLive(own) ? (
            <button
              className={main}
              {...hint(shelf.state(own))}
              onClick={() => {
                shelf.choose(own.key)
                show()
              }}
            >
              Show progress
            </button>
          ) : own && !newer && own.here?.profiles.length ? (
            <span className="have t-small muted">
              <Icon name="check" />
              In library
            </span>
          ) : (
            <button
              className={main}
              disabled={!set?.revision}
              {...hint(set && !set.revision ? 'It has nothing to install yet' : undefined)}
              onClick={install}
            >
              {own?.here?.profiles.length ? 'Update' : 'Install'}
            </button>
          )}
        </div>
      </div>
      <div
        className={'body' + (tab === 'Mods' ? ' lines' : '')}
        role="tabpanel"
        aria-label={tab}
        tabIndex={0}
        ref={body}
        aria-busy={!details && !error}
      >
        {error && (
          <div className="need" role="alert">
            <span className="t-body">{error}</span>
            {!details && (
              <button className="at-use t-small" onClick={() => setTries(tries + 1)}>
                Try again
              </button>
            )}
          </div>
        )}
        {tab === 'Mods' && details && (
          <ModTable
            key={key}
            label={'Mods of ' + name}
            column="Here"
            tabs={[
              ['All', lines],
              ['Optional', lines.filter(({ optional }) => optional)],
              ['In library', lines.filter(({ here }) => here)],
            ]}
          />
        )}
        {tab === 'Details' && set && (
          <>
            {(set.picture ?? set.thumbnail) && (
              <img
                key={set.slug}
                className="big"
                src={(set.picture ?? set.thumbnail)!}
                alt=""
                referrerPolicy="no-referrer"
              />
            )}
            <h2 className="t-title">{name}</h2>
            <p className="t-small muted">{[set.author, set.category].filter(Boolean).join(', ')}</p>
            <dl className="stats">
              {facts.map(
                ([label, value]) =>
                  value && (
                    <div key={label}>
                      <dt className="t-small muted">{label}</dt>
                      <dd className="t-strong">{value}</dd>
                    </div>
                  ),
              )}
            </dl>
            {warning && <p className="t-small warn">{warning}</p>}
            {(about.length > 0 || set.summary) && <h3 className="t-small">Description</h3>}
            {(about.length ? about : plain(set.summary)).map((part, i) => (
              <p key={i} className="t-body">
                {part}
              </p>
            ))}
            {read.length > 0 && <h3 className="t-small">Instructions</h3>}
            {read.map((part, i) => (
              <p key={i} className="t-body">
                {part}
              </p>
            ))}
          </>
        )}
      </div>
    </section>
  )
}
