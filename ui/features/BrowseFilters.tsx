import { useEffect, useState, type ReactNode } from 'react'
import type { Facets, NexusApi, NexusQuery, Range, Sort } from '../nexus'
import { Icon } from '../icons'
import { hint } from './Hint'
import { failure } from './failure'

/** The mark on the picture of something with adult content. */
export const Adult = ({ what }: { what: 'mod' | 'collection' }) => (
  <span className="adult" role="img" aria-label={`Adult ${what}`} data-hint={`Adult ${what}`}>
    <Icon name="adult" />
  </span>
)

/** What the person typed or chose. Numbers stay text, and sizes are in MB. */
export type Filters = {
  /** Days, or "x" for the two in `days`. */
  dates: string
  days: [string, string]
  categories: string[]
  /** Whether a mod must have the tag or must not. */
  tags: Record<string, boolean>
  languages: string[]
  original: boolean
  description: string
  author: string
  uploader: string
  adult: 'show' | 'hide' | 'only'
  size: [string, string]
  downloads: [string, string]
  endorsements: [string, string]
  updated: boolean
  missing: boolean
}
export const blank: Filters = {
  dates: '',
  days: ['', ''],
  categories: [],
  tags: {},
  languages: [],
  original: false,
  description: '',
  author: '',
  uploader: '',
  adult: 'show',
  size: ['', ''],
  downloads: ['', ''],
  endorsements: ['', ''],
  updated: false,
  missing: false,
}
const DATES = [
  ['', 'All time'],
  ['1', 'Last 24 hours'],
  ['7', 'Last 7 days'],
  ['14', 'Last 14 days'],
  ['28', 'Last 28 days'],
  ['365', 'Last year'],
  ['x', 'Custom'],
]
/** The tag that Nexus Mods has for these. */
const TRANSLATION = 'Translation'
const DAY = 24 * 60 * 60

/** What to ask Nexus Mods for. `own` are the mods in the library. Settings can hide adult mods. */
export function ask(
  filters: Filters,
  more: { text: string; sort: Sort; up: boolean; seed: number },
  own: number[],
  adult: boolean,
): NexusQuery {
  const { dates, days, tags } = filters
  const day = (text: string) =>
    text ? Math.max(0, Date.parse(text + 'T00:00') / 1000) || null : null
  const until = day(days[1])
  const range = (values: [string, string], unit = 1) =>
    values.map((v) =>
      v.trim() && Number(v) >= 0 ? Math.min(Math.round(Number(v) * unit), 2 ** 31 - 1) : null,
    ) as Range
  const custom = dates === 'x'
  return {
    ...more,
    offset: 0,
    since: custom
      ? day(days[0])
      : dates
        ? Math.floor(Date.now() / 1000) - Number(dates) * DAY
        : null,
    until: custom && until ? until + DAY - 1 : null,
    categories: filters.categories,
    languages: filters.languages,
    tags: Object.keys(tags).filter((tag) => tags[tag]),
    withoutTags: [
      ...Object.keys(tags).filter((tag) => !tags[tag]),
      ...(filters.original ? [TRANSLATION] : []),
    ],
    description: filters.description,
    author: filters.author,
    uploader: filters.uploader,
    adult: adult ? { hide: false, show: null, only: true }[filters.adult] : false,
    size: range(filters.size, 1024),
    downloads: range(filters.downloads),
    endorsements: range(filters.endorsements),
    updated: filters.updated,
    withoutMods: filters.missing ? own : [],
  }
}

/** Every filter in use, and the filters without it. */
export function active(filters: Filters, adult: boolean): [string, Partial<Filters>][] {
  const { dates, days, categories, languages, tags } = filters
  const span = (label: string, key: 'size' | 'downloads' | 'endorsements', unit = '') => {
    const [from, to] = filters[key]
    const text =
      from && to
        ? `${label} ${from} to ${to}${unit}`
        : from
          ? `${label} from ${from}${unit}`
          : `${label} up to ${to}${unit}`
    return (from || to) && [text, { [key]: ['', ''] }]
  }
  const word = (label: string, key: 'description' | 'author' | 'uploader') =>
    filters[key].trim() && [label + filters[key].trim(), { [key]: '' }]
  const [from, to] = days.map((day) => day && date(Date.parse(day + 'T00:00')))
  return [
    dates === 'x'
      ? (from || to) && [
          from && to ? `${from} to ${to}` : from ? 'From ' + from : 'Until ' + to,
          { dates: '', days: ['', ''] },
        ]
      : dates && [DATES.find(([value]) => value === dates)![1], { dates: '' }],
    ...categories.map((name) => [name, { categories: categories.filter((c) => c !== name) }]),
    ...Object.entries(tags).map(([name, on]) => {
      const { [name]: _, ...rest } = tags
      return [on ? name : 'Not ' + name, { tags: rest }]
    }),
    ...languages.map((name) => [name, { languages: languages.filter((l) => l !== name) }]),
    filters.original && ['No translations', { original: false }],
    word('Description: ', 'description'),
    word('By ', 'author'),
    word('Uploaded by ', 'uploader'),
    span('Size', 'size', ' MB'),
    span('Downloads', 'downloads'),
    span('Endorsements', 'endorsements'),
    adult &&
      filters.adult !== 'show' && [
        filters.adult === 'only' ? 'Adult content only' : 'No adult content',
        { adult: 'show' },
      ],
    filters.updated && ['Updated since release', { updated: false }],
    filters.missing && ['Not in library', { missing: false }],
  ].filter(Boolean) as [string, Partial<Filters>][]
}

/** "3 Dec", with the year if it is another one. */
export function date(at: number): string {
  const day = new Date(at)
  if (Number.isNaN(day.getTime())) return ''
  const year = day.getFullYear() === new Date().getFullYear() ? undefined : 'numeric'
  return day.toLocaleDateString('en-GB', { day: 'numeric', month: 'short', year })
}

const tick = (label: string, on: boolean, go: (on: boolean) => void) => (
  <label key={label} className="tk t-small">
    <input type="checkbox" checked={on} onChange={(e) => go(e.currentTarget.checked)} />
    <span>{label}</span>
  </label>
)
/** Ticking one unticks the other. With none, both kinds show. */
export const AdultTicks = ({
  value,
  set,
}: {
  value: Filters['adult']
  set: (value: Filters['adult']) => void
}) => (
  <div className="f" role="group" aria-label="Content options">
    <span className="t-small muted">Content options</span>
    {tick('Hide adult content', value === 'hide', (on) => set(on ? 'hide' : 'show'))}
    {tick('Show only adult content', value === 'only', (on) => set(on ? 'only' : 'show'))}
  </div>
)

export function BrowseFilters({
  api,
  adult,
  filters,
  change,
  close,
}: {
  api: NexusApi
  /** Whether Settings show adult mods. */
  adult: boolean
  filters: Filters
  change: (next: Partial<Filters>) => void
  close: () => void
}) {
  const [facets, setFacets] = useState<Facets>()
  const [error, setError] = useState('')
  const [tries, setTries] = useState(0)
  const [find, setFind] = useState('')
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

  const group = (label: string, key: 'categories' | 'languages', extra?: ReactNode) => {
    const names = new Set([...Object.keys(facets?.[key] ?? {}), ...filters[key]])
    return (
      <div className="f" role="group" aria-label={label}>
        <span className="t-small muted">{label}</span>
        {extra}
        <div className="ticks">
          {[...names]
            .sort((a, b) => a.localeCompare(b))
            .map((name) =>
              tick(name, filters[key].includes(name), (on) =>
                change({
                  [key]: on ? [...filters[key], name] : filters[key].filter((n) => n !== name),
                }),
              ),
            )}
        </div>
      </div>
    )
  }
  const words = (label: string, key: 'description' | 'author' | 'uploader') => (
    <label className="f">
      <span className="t-small muted">{label}</span>
      <input
        className="t-small"
        type="search"
        value={filters[key]}
        onChange={(e) => change({ [key]: e.currentTarget.value })}
      />
    </label>
  )
  const pair = (key: 'days' | 'size' | 'downloads' | 'endorsements', at: number, text: string) => ({
    [key]: filters[key].map((old, i) => (i === at ? text : old)) as [string, string],
  })
  const range = (label: string, key: 'size' | 'downloads' | 'endorsements', unit = '') => (
    <div className="f">
      <span className="t-small muted">{label + unit}</span>
      <div className="two">
        {['From', 'To'].map((side, at) => (
          <input
            key={side}
            className="t-small"
            type="number"
            min={0}
            placeholder={side}
            aria-label={`${label} ${side.toLowerCase()}`}
            value={filters[key][at]}
            onChange={(e) => change(pair(key, at, e.currentTarget.value))}
          />
        ))}
      </div>
    </div>
  )
  const { tags } = filters
  const counts = facets?.tags ?? {}
  const typed = find.trim().toLowerCase()
  const found = (typed ? Object.keys(counts) : [])
    .filter((tag) => !(tag in tags) && tag.toLowerCase().includes(typed))
    .sort((a, b) => counts[b] - counts[a])
    .slice(0, 6)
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
      <label className="f">
        <span className="t-small muted">Dates</span>
        <select
          className="t-small"
          value={filters.dates}
          onChange={(e) => change({ dates: e.currentTarget.value })}
        >
          {DATES.map(([value, text]) => (
            <option key={value} value={value}>
              {text}
            </option>
          ))}
        </select>
      </label>
      {filters.dates === 'x' && (
        <div className="two days">
          {['From', 'To'].map((side, at) => [
            <span key={side} className="t-small muted">
              {side}
            </span>,
            <input
              key={side + 'date'}
              className="t-small"
              type="date"
              aria-label={side + ' date'}
              value={filters.days[at]}
              onChange={(e) => change(pair('days', at, e.currentTarget.value))}
            />,
          ])}
        </div>
      )}
      {group('Category', 'categories')}
      <div className="f">
        <span className="t-small muted">Tags</span>
        <input
          className="t-small"
          type="search"
          placeholder="Find a tag"
          aria-label="Find a tag"
          value={find}
          onChange={(e) => setFind(e.currentTarget.value)}
        />
        <div className="tagset" hidden={!found.length && !Object.keys(tags).length}>
          {[...Object.keys(tags), ...found].map((tag) => {
            const on = tags[tag]
            const { [tag]: _, ...rest } = tags
            return (
              <button
                key={tag}
                className={'chip t-small' + (on === undefined ? '' : on ? ' yes' : ' no')}
                aria-label={tag + (on === undefined ? '' : on ? ', must have' : ', must not have')}
                {...hint(on === undefined ? 'Must have it' : on ? 'Must not have it' : 'Any')}
                onClick={() =>
                  change({ tags: on === false ? rest : { ...tags, [tag]: on === undefined } })
                }
              >
                <span>{tag}</span>
              </button>
            )
          })}
        </div>
      </div>
      {words('Description', 'description')}
      {words('Author', 'author')}
      {words('Uploader', 'uploader')}
      {group(
        'Language',
        'languages',
        tick('Hide translations', filters.original, (original) => change({ original })),
      )}
      {adult && <AdultTicks value={filters.adult} set={(adult) => change({ adult })} />}
      {range('File size', 'size', ', MB')}
      {range('Downloads', 'downloads')}
      {range('Endorsements', 'endorsements')}
      {tick('Updated since release', filters.updated, (updated) => change({ updated }))}
      {tick('Not in library', filters.missing, (missing) => change({ missing }))}
    </div>
  )
}
