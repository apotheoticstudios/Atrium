import { Fragment, useEffect, useMemo, useRef, useState } from 'react'
import { Icon } from '../icons'
import type { NexusFile, NexusMod, Source } from '../nexus'
import { linkOf } from '../sites'
import type { Row, Variant } from '../types'
import type { Choice, Option } from './advice'
import { date } from './BrowseFilters'
import { Download, Get, Quick, stageOf } from './Downloads'
import { failure } from './failure'
import { bytes, isFile, nexusId, older, plain, short } from './format'
import { hint } from './Hint'
import {
  aboutFile,
  going,
  newerOf,
  required,
  SKSE,
  unfit,
  type Nexus,
  type NexusCache,
  type Wanted,
} from './nexus'
import { fitOf, lacks, loaderOf, mainOf, pick } from './skyrim'
import { Thanks } from './Thanks'
import { useDetails } from './Versions'
import { isProgram } from './programs'
import { list } from './words'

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
/** The pages whose mod is in the library, but not on in a profile. If one has several mods, only
 * the person knows which one is meant. */
export function idleOf(own: Own, rows: Row[], variants: Variant[]): Set<number> {
  const used = new Set(rows.flatMap((row) => (row.enabled ? row.variantId : [])))
  const on = new Set(variants.flatMap((v) => (used.has(v.id) ? v.modId : [])))
  const idle = [...own].filter(
    ([, all]) =>
      all.every((v) => v.modId === all[0].modId) && !on.has(all[0].modId) && !all.every(isProgram),
  )
  return new Set(idle.map(([page]) => page))
}
/** When Atrium found out that these versions are the newest, in milliseconds. Those that an
 * installation found have the number of their page and file. */
export const newestOf = (
  sources: Source[] | undefined,
  runtime?: string | null,
  right: Record<string, number> = {},
  variants: Variant[] = [],
) => {
  const files = new Map(variants.map(({ id, archive }) => [id, archive]))
  return new Map([
    ...Object.entries(right),
    ...(sources?.flatMap(({ variantId, outcome, checked }) =>
      outcome?.type === 'current' ||
      (outcome?.type === 'newer' && !newerOf(outcome, runtime, files.get(variantId)))
        ? [[variantId, (checked ?? 0) * 1000] as const]
        : [],
    ) ?? []),
  ])
}
export function mark(
  mod: NexusMod,
  own: Own,
  newest: Map<string, number>,
): '' | 'In library' | 'Update' {
  const files = own.get(mod.modId)
  if (!files) return ''
  // The number of a page is often not the one of its file.
  const changed = Date.parse(mod.updatedAt ?? '')
  const isNewest = ({ id, archive }: Variant) =>
    newest.get(id)! >= changed || newest.get(`${mod.modId}-${archive?.nexus?.fileId}`)! >= changed
  if (files.some(isNewest)) return 'In library'
  return files.every(({ version }) => older(version, mod.version ?? '')) ? 'Update' : 'In library'
}

const groups = [
  { label: 'Main files', has: ['MAIN'] },
  { label: 'Updates', has: ['UPDATE'] },
  { label: 'Optional files', has: ['OPTIONAL', 'MISCELLANEOUS'] },
  { label: 'Old files', has: ['OLD_VERSION', 'ARCHIVED'] },
]
/** Nexus Mods sends numbers of this size as text. */
const sizeOf = (file: NexusFile) => bytes(Number(file.sizeInBytes))

export function BrowseMod({
  id,
  listed,
  api,
  nexus,
  own,
  idle,
  newest,
  open,
  settings,
}: {
  id: number
  /** What the list knows about it, until everything is there. */
  listed: NexusMod | undefined
  api: NexusCache
  nexus: Nexus
  own: Own
  idle: Set<number>
  newest: Map<string, number>
  open: (id: number) => void
  settings: () => void
}) {
  const { details, error: lost, again } = useDetails(api, id)
  const [problem, setProblem] = useState('')
  const error = problem || lost
  const [tab, setTab] = useState<'Details' | 'Files'>('Details')
  const body = useRef<HTMLDivElement>(null)
  useEffect(() => {
    setProblem('')
    setTab(nexus.choosing === id ? 'Files' : 'Details')
    body.current?.scrollTo?.(0, 0)
  }, [id, nexus.choosing])
  const ready = details
  const mod = ready?.mod ?? listed
  const text = useMemo(() => plain(ready?.description ?? ''), [ready])
  const files = ready?.files ?? []
  const main = pick(files, nexus.runtime)
  // Whoever sees another version than the page's should know why.
  const other = main && main !== mainOf(files) && fitOf(main, files, nexus.runtime) > 2
  const none = lacks(files, nexus.runtime) && !main
  const loader = loaderOf(main, files)
  const got = (file: NexusFile) => !!own.get(id)?.some((v) => isFile(v.archive, file))
  const wanted = (file: NexusFile): Wanted => ({
    id,
    file: file.fileId,
    about: aboutFile(ready!, file),
  })
  const site = () => void api.open(id).catch((err) => setProblem(failure(err).message))
  const have = (
    <span className="have t-small muted">
      <Icon name="check" />
      In library
    </span>
  )
  // Without them, the mod does not work.
  const absent = (other: number) => !own.has(other) && !nexus.inGame(other)
  const missing = ready ? required(ready).filter(absent) : []
  const choices = ready ? nexus.choices(ready) : []
  const pickOf = ({ picked, on, advice }: Choice) => picked ?? on ?? advice?.option
  const chosen = choices.flatMap((choice) => {
    const pick = pickOf(choice)
    return pick && pick !== choice.on ? pick.id : []
  })
  const waits = choices.every(pickOf) ? undefined : 'First pick one of the mods that it needs'
  /** Those that are not on their way. */
  const left = missing.filter((other) => !stageOf(nexus, other))
  const coming = nexus.loads?.some(
    (load) => load.modId === id && (going(load) || nexus.installing.has(load.id)),
  )
  const nameOf = (other: number) =>
    ready!.needs.find((need) => Number(need.modId) === other)!.modName ?? 'Mod ' + other
  const along = [
    ...(loader && !got(loader) ? [loader.name ?? loader.filename] : []),
    ...[...new Set([...missing, ...chosen.filter(absent)])].map(nameOf),
  ]
  const label = mod && mark(mod, own, newest) === 'Update' ? 'Update' : 'Install'
  /** What the profile has of a mod on the list, or the button that gets it. */
  const stateOf = (other: number, name: string) =>
    nexus.inGame(other) && !own.has(other) ? (
      <span className="have t-small muted">
        <Icon name="check" />
        {other === SKSE ? 'In the game folder' : 'Part of your Skyrim'}
      </span>
    ) : own.has(other) && !idle.has(other) ? (
      have
    ) : (
      <Quick
        nexus={nexus}
        id={other}
        name={name}
        mark={own.has(other) ? 'In library' : ''}
        idle={idle.has(other)}
      />
    )
  /** Several mods of which one is enough. */
  const oneOf = (choice: Choice) => {
    const { options, on, advice } = choice
    const pick = pickOf(choice)
    const set = (option: Option) => nexus.pick(ready!, choice.id, option.id)
    return (
      <Fragment key={choice.id}>
        <h3 className="t-small">Choose one</h3>
        <div
          className="pickone"
          role="radiogroup"
          aria-label="Choose one"
          onKeyDown={(e) => {
            const by = { ArrowDown: 1, ArrowUp: -1 }[e.key]
            if (!by) return
            e.preventDefault()
            const at = pick ? options.indexOf(pick) + by : 0
            const next = options[(at + options.length) % options.length]
            set(next)
            e.currentTarget.querySelector<HTMLElement>(`[value="${next.id}"]`)!.focus()
          }}
        >
          {options.map((option, i) => (
            <Fragment key={i}>
              <div className="one">
                <button
                  className="at-side t-body"
                  role="radio"
                  value={option.id}
                  aria-checked={option === pick}
                  tabIndex={option === (pick ?? options[0]) ? 0 : -1}
                  {...hint(option.note || undefined)}
                  onClick={() => set(option)}
                >
                  <span>{option.name}</span>
                </button>
                {option === on || (main && got(main)) ? (
                  stateOf(option.id, option.name)
                ) : (
                  <button
                    className="at-tool t-small"
                    aria-label={'Open ' + option.name}
                    onClick={() => open(option.id)}
                  >
                    Open
                  </button>
                )}
              </div>
              {option === advice?.option && !on && (
                <p className="t-small why">Recommended: {advice.why}</p>
              )}
            </Fragment>
          ))}
        </div>
      </Fragment>
    )
  }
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
          {main && got(main) && (!loader || got(loader)) ? (
            idle.has(id) ? (
              <Quick
                nexus={nexus}
                id={id}
                name={mod?.name ?? 'Mod ' + id}
                mark="In library"
                idle
                className="at-btn t-strong primary"
              />
            ) : (
              have
            )
          ) : main ? (
            <Get
              nexus={nexus}
              wanted={wanted(main)}
              label={label}
              off={unfit(main) ?? waits}
              go={() => void nexus.install([id])}
              className="at-btn t-strong primary"
            />
          ) : (
            <button
              className="at-btn t-strong primary"
              disabled={!files.length}
              onClick={() => setTab('Files')}
            >
              {label}
            </button>
          )}
        </div>
      </div>
      {main && unfit(main) && (
        <div className="now">
          <span className="t-small">{unfit(main)}</span>
        </div>
      )}
      {(none || (other && !got(main))) && (
        <div className="now">
          <span className="t-small">
            {none
              ? `The files here are for other versions than your Skyrim ${nexus.runtime}.`
              : `Installs ${main!.version || main!.name}, the newest for Skyrim ${nexus.runtime}.`}
          </span>
        </div>
      )}
      {main && !got(main) && !coming && along.length > 0 && (
        <div className="now">
          <span className="t-small" data-hint={along.join('\n')}>
            Also installs {list(along)}.
          </span>
        </div>
      )}
      <Download nexus={nexus} id={id} />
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
                      {(off || !fitOf(file, files, nexus.runtime)) && (
                        <span className="t-small muted">{off ?? 'For another Skyrim'}</span>
                      )}
                    </div>
                    {got(file) ? (
                      have
                    ) : (
                      <Get nexus={nexus} wanted={wanted(file)} said={name} off={off} />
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
            <Thanks nexus={nexus} id={id} version={own.get(id)?.[0].version ?? mod.version ?? ''} />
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
            {ready &&
              [false, true].map((optional) => {
                const own = ready.needs.filter(
                  (need) => need.optional === optional && need.choice == null,
                )
                // Those that are certain come first.
                const needs = own.sort((a, b) => Number(!!a.check) - Number(!!b.check))
                const ones = !optional && choices.map(oneOf)
                if (!needs.length) return <Fragment key={String(optional)}>{ones}</Fragment>
                return (
                  <Fragment key={String(optional)}>
                    <h3 className="t-small also">
                      <span>{optional ? 'Optional' : 'Needs'}</span>
                      {!optional && left.length > 1 && (
                        <button
                          className="at-tool t-small"
                          onClick={() => void nexus.install(left)}
                        >
                          Install all {left.length}
                        </button>
                      )}
                    </h3>
                    {needs.map((need, i) => {
                      const other = Number(need.modId)
                      // Others are for another game, or not on Nexus Mods at all.
                      const here = need.gameId === '1704' && other > 0
                      const name = need.modName ?? 'Mod ' + need.modId
                      const link = here || !nexus.sites.api ? undefined : linkOf(need.url ?? '')
                      return (
                        <div key={i} className="need">
                          <div className="w">
                            {here ? (
                              <button
                                className="at-link t-body"
                                {...hint('Open ' + name)}
                                onClick={() => open(other)}
                              >
                                {name}
                              </button>
                            ) : (
                              <span className="t-body">{name}</span>
                            )}
                            {link && <span className="t-small muted">{link.host}</span>}
                            {need.check && (
                              <span
                                className="t-small"
                                data-hint="Its author does not say clearly who needs it"
                              >
                                Check this one
                              </span>
                            )}
                            {need.notes && (
                              <span className="t-small muted" data-hint={need.notes}>
                                {need.notes}
                              </span>
                            )}
                          </div>
                          {here ? (
                            stateOf(other, name)
                          ) : link ? (
                            <button
                              className="at-use t-small"
                              aria-label={`Open site of ${name}`}
                              {...hint(`Opens ${link.host} in a window of its own`)}
                              onClick={() => void nexus.sites.openPage(link.page)}
                            >
                              Open site
                            </button>
                          ) : (
                            <span className="t-small muted">On another site</span>
                          )}
                        </div>
                      )
                    })}
                    {ones}
                  </Fragment>
                )
              })}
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
