import { useEffect, useState } from 'react'
import { Icon } from '../icons'
import type { NexusDetails, NexusFile } from '../nexus'
import type { Profile, Variant } from '../types'
import { date } from './BrowseFilters'
import { failure } from './failure'
import { bytes, isFile, nexusId } from './format'
import { hint } from './Hint'
import type { Family } from './Library'
import { aboutFile, unfit, type Nexus, type NexusCache } from './nexus'
import { Tool } from './Toolbar'
import { list } from './words'

/** Asks for a mod once it stays open for a moment, because the arrow keys can pass many. */
export function useDetails(api: NexusCache | undefined, id: number | undefined) {
  const [asked, setAsked] = useState<{ id: number; details?: NexusDetails; error?: string }>()
  const [tries, setTries] = useState(0)
  useEffect(() => {
    if (!api || !id || api.known(id)) return
    let wanted = true
    const timer = setTimeout(() => {
      api.details(id).then(
        (details) => wanted && setAsked({ id, details }),
        (err) => wanted && setAsked({ id, error: failure(err).message }),
      )
    }, 200)
    return () => {
      wanted = false
      clearTimeout(timer)
    }
  }, [api, id, tries])
  const own = asked?.id === id ? asked : undefined
  return {
    details: own?.details ?? (id ? api?.known(id) : undefined),
    error: own?.error ?? '',
    again: () => {
      setAsked(undefined)
      setTries(tries + 1)
    },
  }
}
export type About = ReturnType<typeof useDetails>

/** The mod on Nexus Mods that the versions came from. */
export const idOf = (versions: Variant[]) =>
  versions.map((v) => nexusId(v.archive)).find((id) => id)

/** The files on Nexus Mods that are other versions of the ones in the library. */
export function lineUp(versions: Variant[], files: NexusFile[]) {
  const has = (file: NexusFile) => versions.some((v) => isFile(v.archive, file))
  const groups = new Set(files.filter((f) => f.groupId && has(f)).map((f) => f.groupId))
  const current = (f: NexusFile) =>
    ['MAIN', 'UPDATE', 'OPTIONAL', 'MISCELLANEOUS'].includes(f.category ?? '')
  const newest = (files: NexusFile[]) => files.sort((a, b) => (b.date ?? 0) - (a.date ?? 0))
  const own = files.filter((f) => has(f) || groups.has(f.groupId))
  // One page can have several different mods. The group says which file replaces which.
  const sure = own.some(current)
  const now = sure ? own.filter(current) : files.filter((f) => f.category === 'MAIN')
  return {
    now: newest(now.filter((f) => !has(f))),
    old: newest(own.filter((f) => f.category === 'OLD_VERSION' && !has(f))),
    unsure: !sure,
  }
}

/** The versions of a mod in the library and on Nexus Mods, to use, install or delete. */
export function Versions({
  mod,
  profile,
  profiles,
  about,
  nexus,
  offer,
  use,
  remove,
}: {
  mod: Family
  /** The open one. */
  profile: Profile
  profiles: Profile[]
  about: About
  nexus: Nexus
  /** Asks for a ZIP to import. */
  offer: () => void
  use: (version: Variant) => void
  remove?: (version: Variant) => void
}) {
  const [older, setOlder] = useState(false)
  useEffect(() => setOlder(false), [mod.id])
  const { versions, used } = mod
  const several = versions.length > 1
  const id = idOf(versions)
  const { details, error, again } = about
  const files = details && lineUp(versions, details.files)
  const { job } = nexus
  const chosen = used.get(profile.id)
  return (
    <>
      <h3 className="t-small">{several ? 'Versions' : 'Version'}</h3>
      {versions.map((v) => {
        const names = profiles.filter((p) => used.get(p.id) === v).map((p) => p.name)
        // The open profile has its own mark.
        const others = names.filter((name) => name !== profile.name)
        const size = v.archive ? v.archive.bytes + v.archive.expandedBytes : 0
        return (
          <div key={v.id} className={'v' + (remove && several ? ' del' : '')}>
            <div className="w">
              <span className="t-strong">{v.version}</span>
              {several && others.length > 0 && (
                <span className="t-small muted" data-hint={others.join('\n')}>
                  {list(others, 6)}
                </span>
              )}
            </div>
            <span className="t-small muted">{bytes(size)}</span>
            {several &&
              (v === chosen ? (
                <span className="have t-small muted">
                  <Icon name="check" />
                  In use
                </span>
              ) : (
                <button
                  className="at-use t-small"
                  aria-label={'Use version ' + v.version}
                  {...hint('Use it in ' + profile.name)}
                  onClick={() => use(v)}
                >
                  Use
                </button>
              ))}
            {remove && several && (
              <Tool
                label={'Delete version ' + v.version}
                off={names.length ? 'Used in ' + list(names, 6) : undefined}
                onClick={() => remove(v)}
              >
                Delete
              </Tool>
            )}
          </div>
        )
      })}
      {id && nexus.api && (
        <>
          <h3 className="t-small also">
            <span>On Nexus Mods</span>
            {!!files?.old.length && (
              <button
                className="at-tool t-small"
                aria-expanded={older}
                onClick={() => setOlder(!older)}
              >
                {files.old.length} older
              </button>
            )}
          </h3>
          <Download nexus={nexus} id={id} offer={offer} />
          {error ? (
            <div className="v" role="alert">
              <span className="t-small">{error}</span>
              <button className="at-use t-small" onClick={again}>
                Try again
              </button>
            </div>
          ) : (
            !files?.now.length && (
              <p className="t-small muted">{files ? 'Nothing newer' : 'Checking'}</p>
            )
          )}
          {files && files.unsure && files.now.length > 0 && (
            <p className="t-small muted">
              Nexus Mods does not say which of its files replaces yours.
            </p>
          )}
          {files &&
            [...files.now, ...(older ? files.old : [])].map((file) => {
              const off = unfit(file)
              const name = file.name ?? file.filename
              const version = file.version || name
              return (
                <div key={file.fileId} className="v">
                  <div className="w">
                    <span className="t-strong">{version}</span>
                    {(files.unsure || off) && (
                      <span className="t-small muted" data-hint={off ?? name}>
                        {off ?? name}
                      </span>
                    )}
                  </div>
                  <span className="t-small muted">{date((file.date ?? 0) * 1000)}</span>
                  <button
                    className="at-use t-small"
                    aria-label={'Install version ' + version}
                    disabled={!!off || !!job}
                    {...hint(off ?? (job && 'Atrium downloads one file at a time'))}
                    onClick={() =>
                      void nexus.get({
                        id,
                        file: file.fileId,
                        name: `${name} ${file.version ?? ''}`.trim(),
                        about: aboutFile(details!, file),
                        // Without knowing that it replaces this one, it could be another mod.
                        as: files.unsure ? undefined : mod.id,
                      })
                    }
                  >
                    Install
                  </button>
                </div>
              )
            })}
        </>
      )}
    </>
  )
}

/** The download of a mod, and what went wrong with it. */
export function Download({ nexus, id, offer }: { nexus: Nexus; id: number; offer: () => void }) {
  const { job, failed, sent } = nexus
  if (job)
    return (
      <div className="now" role="status">
        <span className="t-small">
          {job.name}
          {!!job.progress?.total && `, ${bytes(job.progress.done)} of ${bytes(job.progress.total)}`}
        </span>
        <div className="at-track">
          <i
            style={{
              width: job.progress?.total ? (job.progress.done / job.progress.total) * 100 + '%' : 0,
            }}
          />
        </div>
      </div>
    )
  if (failed?.id === id)
    return (
      <div className="now" role="alert">
        <span className="t-small">{failed.message}</span>
        <div className="row">
          <button className="at-use t-small" onClick={() => void nexus.get(failed)}>
            Try again
          </button>
        </div>
      </div>
    )
  if (sent !== id) return null
  return (
    <div className="now" role="status">
      <span className="t-small">
        Only Premium accounts can download inside Atrium. Download the file on the page that opened,
        then import the ZIP.
      </span>
      <div className="row">
        <button className="at-use t-small" onClick={offer}>
          Import
        </button>
      </div>
    </div>
  )
}
