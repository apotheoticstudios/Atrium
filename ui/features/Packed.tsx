import { useEffect, useMemo, useState, type ReactNode } from 'react'
import { Arrow, Icon } from '../icons'
import type { Blocker, PreviewApi, PreviewFile } from '../preview'
import type { Variant } from '../types'
import { failure } from './failure'
import { useList, type Column } from './List'
import type { Shown } from './Mods'
import { conflictFiles } from './pairs'
import { hint } from './Hint'
import { Tool } from './Toolbar'
import { count } from './words'

/** One mod whose copies hide those in the archives of another. */
export type Hiding = {
  id: string
  winner: Variant
  other: Variant
  /** The winner has these files outside of archives. */
  loose: boolean
  files: { path: string; from: string }[]
}
const packed = (path: string) => /\.bsa$/i.test(path)

export function hidings(files: PreviewFile[], variants: Map<string, Variant>): Hiding[] {
  const found = new Map<string, Hiding>()
  for (const { path, providers, winnerId } of files) {
    const own = providers.find((p) => p.variantId === winnerId)
    const winner = variants.get(winnerId)
    if (!own || !winner) continue
    const loose = !packed(own.path)
    for (const p of providers) {
      const other = variants.get(p.variantId)
      if (!other || p === own) continue
      const id = `${winnerId} ${p.variantId} ${loose}`
      let hiding = found.get(id)
      if (!hiding) found.set(id, (hiding = { id, winner, other, loose, files: [] }))
      hiding.files.push({ path, from: p.path })
    }
  }
  return [...found.values()].sort((a, b) => b.files.length - a.files.length)
}

const why = ({ loose }: Hiding) => (loose ? 'Loose files' : 'Loads later')
const columns: Column<Hiding>[] = [
  { label: 'Winner', find: 'Search mods and files', value: ({ winner }) => winner.name },
  { label: 'Wins over', grow: true, value: ({ other }) => other.name },
  { label: 'Files', grow: 70, value: ({ files }) => files.length },
  { label: 'Why', grow: true, value: why },
]
const text = ({ winner, other, files }: Hiding) =>
  [winner.name, other.name, ...files.map((file) => file.path)].join('\n')
/** More rows than this in one mod would make the list slow. */
const MOST = 1000

/** Files that several mods have in their BSA archives. The load order decides about those. */
export function Packed({
  shown,
  bar,
  api,
  profile,
  report,
  variants,
  go,
}: Pick<Shown, 'profile' | 'report' | 'variants' | 'go'> & {
  shown: boolean
  bar: (tools: ReactNode) => ReactNode
  api: PreviewApi
}) {
  const analysis = report?.analysis
  const id = analysis?.id
  const [found, setFound] = useState<{ id: number; files: PreviewFile[]; bad: Blocker[] }>()
  const [error, setError] = useState('')
  const [tries, setTries] = useState(0)
  const [open, setOpen] = useState<Set<string>>(new Set())
  useEffect(() => {
    if (!shown || id === undefined || found?.id === id) return
    let wanted = true
    setError('')
    void (async () => {
      const { id: own, revision } = profile
      const { blockers } = await api.archives(id, { id: own, revision })
      const files = await conflictFiles(api, id, () => wanted, true)
      if (wanted) setFound({ id, files, bad: blockers })
    })().catch((err) => {
      const { code, message } = failure(err)
      // The profile changed, so its next check is on its way.
      if (wanted && !code?.startsWith('STALE')) setError(message)
    })
    return () => {
      wanted = false
    }
  }, [api, shown, id, tries])
  const items = useMemo(() => hidings(found?.files ?? [], variants), [found, variants])
  const list = useList('archives', columns, items, text)
  if (!shown) return null

  const bad = found?.bad ?? []
  const waiting = !!analysis && found?.id !== id
  function flip(id: string) {
    const next = new Set(open)
    if (!next.delete(id)) next.add(id)
    setOpen(next)
  }
  return (
    <>
      {bar(
        <>
          <Tool title="The plugin that loads later wins" onClick={() => go('plugins')}>
            Open Plugins
          </Tool>
          {bad.length > 0 && (
            <p
              className="at-fail t-small"
              role="alert"
              data-hint={bad.map(({ path, message }) => `${path}: ${message}`).join('\n')}
            >
              <Icon name="cross" />
              {bad.length === 1
                ? `Can’t read ${bad[0].path}`
                : `Can’t read ${count(bad.length, 'archive')}`}
            </p>
          )}
        </>,
      )}
      <div
        role="table"
        aria-label="Files in archives"
        aria-busy={waiting}
        className="at-sheet table at-mods at-packed"
        style={list.style}
      >
        {list.head}
        {!error &&
          list.shown.map((hiding) => {
            const isOpen = open.has(hiding.id)
            const files = list.query
              ? hiding.files.filter(({ path }) => path.toLowerCase().includes(list.query))
              : []
            const all = files.length ? files : hiding.files
            return [
              <div
                key={hiding.id}
                role="row"
                className="at-mod dir"
                onClick={() => flip(hiding.id)}
              >
                <span role="cell" className="path">
                  <button
                    className="at-open"
                    aria-label={`Files that ${hiding.winner.name} wins over ${hiding.other.name}`}
                    aria-expanded={isOpen}
                  >
                    <Arrow />
                  </button>
                  <b className="t-strong" data-hint={hiding.winner.name}>
                    {hiding.winner.name}
                  </b>
                </span>
                <span role="cell" className="t-body" data-hint={hiding.other.name}>
                  {hiding.other.name}
                </span>
                <span role="cell" className="t-num muted">
                  {hiding.files.length.toLocaleString('en-US')}
                </span>
                <span
                  role="cell"
                  className="t-small muted"
                  {...hint(
                    hiding.loose
                      ? 'Skyrim takes files outside of archives first'
                      : 'Its plugin comes later in the load order',
                  )}
                >
                  {why(hiding)}
                </span>
              </div>,
              ...(isOpen ? all.slice(0, MOST) : []).map(({ path, from }) => (
                <div key={hiding.id + path} role="row" className="at-mod f">
                  <span role="cell" className="t-small" data-hint={path}>
                    {path}
                  </span>
                  <span role="cell" className="t-small muted" data-hint={from}>
                    {from}
                  </span>
                </div>
              )),
              isOpen && all.length > MOST && (
                <p key={hiding.id + ' more'} className="more t-small muted">
                  And {count(all.length - MOST, 'more file')}
                </p>
              ),
            ]
          })}
        {error ? (
          <div className="at-none t-small" role="alert">
            <p>{error}</p>
            <button className="at-btn t-strong" onClick={() => setTries(tries + 1)}>
              Try again
            </button>
          </div>
        ) : (
          !list.shown.length && (
            <p className="at-none t-small">
              {waiting
                ? 'Reading the archives'
                : list.query
                  ? 'Nothing matches.'
                  : 'No two mods have the same files in archives.'}
            </p>
          )
        )}
      </div>
    </>
  )
}
