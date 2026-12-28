import { useEffect, useMemo, useRef, useState } from 'react'
import { Icon } from '../icons'
import type { NexusFile, NexusMod } from '../nexus'
import type { Variant } from '../types'
import { date } from './BrowseFilters'
import { failure } from './failure'
import { bytes, isFile, nexusId, older, plain, short } from './format'
import { hint } from './Hint'
import { aboutFile, mainOf, unfit, type Nexus, type NexusCache } from './nexus'
import { Download, useDetails } from './Versions'

/** Versions in the library that came from Nexus Mods, by the number of their mod there. */
export type Own = Map<number, Variant[]>
export function ownFiles(variants: Variant[]): Own {
  const own: Own = new Map()
  for (const variant of variants) {
    const id = nexusId(variant.archive)
    if (id) own.set(id, [...(own.get(id) ?? []), variant])
  }
  return own
}
export function mark(mod: NexusMod, own: Own): '' | 'In library' | 'Update' {
  const files = own.get(mod.modId)
  if (!files) return ''
  return files.every(({ version }) => older(version, mod.version ?? '')) ? 'Update' : 'In library'
}

const groups = [
  { label: 'Main files', has: ['MAIN'] },
  { label: 'Updates', has: ['UPDATE'] },
  { label: 'Optional files', has: ['OPTIONAL', 'MISCELLANEOUS'] },
  { label: 'Old files', has: ['OLD_VERSION'] },
]
/** Nexus Mods sends numbers of this size as text. */
const sizeOf = (file: NexusFile) => bytes(Number(file.sizeInBytes))

export function BrowseMod({
  id,
  listed,
  api,
  nexus,
  own,
  open,
  offer,
  settings,
}: {
  id: number
  /** What the list knows about it, until everything is there. */
  listed: NexusMod | undefined
  api: NexusCache
  nexus: Nexus
  own: Own
  open: (id: number) => void
  /** Asks for a ZIP to import. */
  offer: () => void
  settings: () => void
}) {
  const { details, error: lost, again } = useDetails(api, id)
  const [problem, setProblem] = useState('')
  const error = problem || lost
  const [tab, setTab] = useState<'Details' | 'Files'>('Details')
  const body = useRef<HTMLDivElement>(null)
  useEffect(() => {
    setProblem('')
    setTab('Details')
    body.current?.scrollTo?.(0, 0)
  }, [id])
  const ready = details
  const mod = ready?.mod ?? listed
  const text = useMemo(() => plain(ready?.description ?? ''), [ready])
  const files = ready?.files ?? []
  const main = mainOf(files)
  const { job } = nexus
  const got = (file: NexusFile) => !!own.get(id)?.some((v) => isFile(v.archive, file))
  const get = (file: NexusFile) =>
    void nexus.get({
      id,
      file: file.fileId,
      name: file.name ?? file.filename,
      about: aboutFile(ready!, file),
    })
  const site = () => void api.open(id).catch((err) => setProblem(failure(err).message))
  const have = (
    <span className="have t-small muted">
      <Icon name="check" />
      In library
    </span>
  )
  const busy = 'Atrium downloads one file at a time'
  const update = mod && mark(mod, own) === 'Update'
  const facts: [string, string | undefined][] = mod
    ? [
        ['Endorsements', short(mod.endorsements ?? 0)],
        ['Downloads', short(mod.downloads ?? 0)],
        ['Version', mod.version ?? undefined],
        ['Updated', date(Date.parse(mod.updatedAt ?? ''))],
        ['Added', date(Date.parse(mod.createdAt ?? ''))],
        ['Size', main ? sizeOf(main) : mod.fileSize ? bytes(mod.fileSize * 1024) : undefined],
      ]
    : []
  if (mod?.adultContent && !nexus.adult)
    return (
      <section className="at-sheet at-page" aria-label="Mod">
        <div className="body">
          <p className="t-body">This mod has adult content, and you have chosen to hide that.</p>
          <div>
            <button className="at-use t-small" onClick={settings}>
              Open Settings
            </button>
          </div>
        </div>
      </section>
    )
  return (
    <section className="at-sheet at-page" aria-label={mod?.name ?? 'Mod'}>
      <div className="hd">
        <div role="tablist" aria-label="Mod">
          {(['Details', 'Files'] as const).map((name) => (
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
                setTab(name === 'Files' ? 'Details' : 'Files')
                const other = e.currentTarget.nextSibling ?? e.currentTarget.previousSibling
                ;(other as HTMLElement).focus()
              }}
            >
              {name}
            </button>
          ))}
        </div>
        <button className="at-tool t-small site" {...hint('Open in the browser')} onClick={site}>
          Nexus page
        </button>
        <div className="get">
          {job ? (
            <button
              className="at-btn t-strong"
              disabled={job.cancelling}
              onClick={() => nexus.cancel()}
            >
              Cancel
            </button>
          ) : main && got(main) ? (
            have
          ) : (
            <button
              className="at-btn t-strong primary"
              disabled={!files.length || (main && !!unfit(main))}
              {...hint(main && unfit(main))}
              onClick={() => (main ? get(main) : setTab('Files'))}
            >
              {update ? 'Update' : 'Install'}
            </button>
          )}
        </div>
      </div>
      {main && unfit(main) && !job ? (
        <div className="now">
          <span className="t-small">{unfit(main)}</span>
        </div>
      ) : (
        <Download nexus={nexus} id={id} offer={offer} />
      )}
      <div className="body" role="tabpanel" aria-label={tab} tabIndex={0} ref={body}>
        {error && (
          <div className="need" role="alert">
            <span className="t-body">{error}</span>
            {!ready && (
              <button className="at-use t-small" onClick={again}>
                Try again
              </button>
            )}
          </div>
        )}
        {tab === 'Files' &&
          groups.map(({ label, has }) => {
            const own = files
              .filter((file) => has.includes(file.category ?? ''))
              .sort((a, b) => (b.date ?? 0) - (a.date ?? 0))
            if (!own.length) return null
            return [
              <h3 key={label} className="t-small">
                {label}
              </h3>,
              ...own.map((file) => {
                const name = file.name ?? file.filename
                const off = unfit(file)
                return (
                  <div key={file.fileId} className="file">
                    <div className="w">
                      <span className="t-body">{name}</span>
                      <span className="t-small muted">
                        {[file.version, sizeOf(file), date((file.date ?? 0) * 1000)]
                          .filter(Boolean)
                          .join(', ')}
                      </span>
                      {off && <span className="t-small muted">{off}</span>}
                    </div>
                    {got(file) ? (
                      have
                    ) : (
                      <button
                        className="at-use t-small"
                        aria-label={'Install ' + name}
                        disabled={!!off || !!job}
                        {...hint(off ?? (job && busy))}
                        onClick={() => get(file)}
                      >
                        Install
                      </button>
                    )}
                  </div>
                )
              }),
            ]
          })}
        {tab === 'Files' && ready && !files.length && <p className="t-body">No files.</p>}
        {tab === 'Details' && mod && (
          <>
            {mod.pictureUrl && (
              <img
                key={mod.pictureUrl}
                className="big"
                src={mod.pictureUrl}
                alt=""
                referrerPolicy="no-referrer"
              />
            )}
            <h2 className="t-title">{mod.name ?? 'Mod ' + id}</h2>
            <p className="t-small muted">
              {/* A tag often has the name of the category. */}
              {[
                ...new Set([
                  mod.author,
                  mod.modCategory?.name,
                  ...(mod.tags ?? []).map((tag) => tag.name),
                ]),
              ]
                .filter(Boolean)
                .join(', ')}
            </p>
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
            {!!ready?.needs.length && (
              <>
                <h3 className="t-small">Needs</h3>
                {ready.needs.map((need, i) => {
                  const other = Number(need.modId)
                  // Others are for another game, or not on Nexus Mods at all.
                  const here = need.gameId === '1704' && other > 0
                  const name = need.modName ?? 'Mod ' + need.modId
                  return (
                    <div key={i} className="need">
                      <span className="t-body" data-hint={need.notes ?? undefined}>
                        {name}
                      </span>
                      {here && own.has(other) ? (
                        have
                      ) : here ? (
                        <button
                          className="at-use t-small"
                          aria-label={'Open ' + name}
                          onClick={() => open(other)}
                        >
                          Open
                        </button>
                      ) : (
                        <span className="t-small muted">On another site</span>
                      )}
                    </div>
                  )
                })}
              </>
            )}
            {(text.length > 0 || mod.summary) && <h3 className="t-small">Description</h3>}
            {(text.length ? text : plain(mod.summary ?? '')).map((part, i) => (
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
