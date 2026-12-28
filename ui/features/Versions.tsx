import { useEffect, useState, type FormEvent } from 'react'
import { Icon } from '../icons'
import type { NexusDetails, NexusFile } from '../nexus'
import type { Profile, Variant } from '../types'
import { date } from './BrowseFilters'
import { Download, Get } from './Downloads'
import { failure } from './failure'
import { isFile, nexusId, nexusPageOf, pageId } from './format'
import { hint } from './Hint'
import type { Family } from './Library'
import { aboutFile, SIGN_IN, unfit, type Nexus, type NexusCache } from './nexus'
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
  const [paging, setPaging] = useState(false)
  useEffect(() => {
    setOlder(false)
    setPaging(false)
  }, [mod.id])
  const { versions, used } = mod
  const several = versions.length > 1
  // The Library says these things next to the list already.
  const library = !!remove
  const id = idOf(versions)
  const { details, error, again } = about
  const files = details && lineUp(versions, details.files)
  const gone = nexus.sources?.some(
    (source) => source.variantId === versions[0].id && source.outcome?.type === 'withdrawn',
  )
  const chosen = used.get(profile.id)
  return (
    <>
      {(several || !library) && <h3 className="t-small">{several ? 'Versions' : 'Version'}</h3>}
      {(several || !library ? versions : []).map((v) => {
        const names = profiles.filter((p) => used.get(p.id) === v).map((p) => p.name)
        // The open profile has its own mark.
        const others = names.filter((name) => name !== profile.name)
        return (
          <div key={v.id} className={'v' + (remove && several ? ' del' : '')}>
            <div className="w">
              <span className="t-strong">{v.version}</span>
              {several && !library && others.length > 0 && (
                <span className="t-small muted" data-hint={others.join('\n')}>
                  {list(others, 6)}
                </span>
              )}
            </div>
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
      {nexus.api && (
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
          {id && (
            <button
              className="at-tool t-small"
              {...hint('Choose the page that this mod is from')}
              aria-expanded={paging}
              onClick={() => setPaging(!paging)}
            >
              Page
            </button>
          )}
        </h3>
      )}
      {nexus.api && (!id || paging) && (
        <Page key={mod.id} nexus={nexus} versions={versions} done={() => setPaging(false)} />
      )}
      {id && nexus.api && (
        <>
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
              <p className="t-small muted">
                {!files
                  ? 'Checking'
                  : gone
                    ? 'The author took this version down.'
                    : 'Nothing newer'}
              </p>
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
                    {files.unsure && (
                      <span className="t-small muted" data-hint={name}>
                        {name}
                      </span>
                    )}
                  </div>
                  <span className="t-small muted">{date((file.date ?? 0) * 1000)}</span>
                  <Get
                    nexus={nexus}
                    said={'version ' + version}
                    off={off}
                    wanted={{
                      id,
                      file: file.fileId,
                      about: aboutFile(details!, file),
                      // Without knowing that it replaces this one, it could be another mod.
                      as: files.unsure ? undefined : mod.id,
                    }}
                  />
                </div>
              )
            })}
        </>
      )}
    </>
  )
}

/** Says which page on Nexus Mods a mod is from, by its link or by the file itself. */
function Page({ nexus, versions, done }: { nexus: Nexus; versions: Variant[]; done: () => void }) {
  const id = idOf(versions)
  const [link, setLink] = useState('')
  const [busy, setBusy] = useState<'link' | 'file'>()
  const [error, setError] = useState('')
  /** Does the same for several versions, and only fails if it worked for none. */
  async function each(
    what: 'link' | 'file',
    versions: Variant[],
    go: (v: Variant) => Promise<unknown>,
  ) {
    if (busy) return
    setBusy(what)
    setError('')
    let [worked, message] = [false, '']
    for (const v of versions) {
      try {
        await go(v)
        worked = true
      } catch (err) {
        const { code, message: text } = failure(err)
        if (code === 'CANCELLED') break
        message ||= text
      }
    }
    setBusy(undefined)
    if (worked) done()
    else setError(message)
  }
  function save(e: FormEvent) {
    e.preventDefault()
    const page = pageId(link)
    const others = versions.filter((v) => !page || nexusId(v.archive) !== page)
    // A link to a file is only about one version.
    const whole = versions.length > 1 && page ? nexusPageOf(page) : link
    void each('link', others.length ? others : versions, (v) =>
      nexus.learn({ type: 'setSource', variantId: v.id, address: whole }),
    )
  }
  const find = () => {
    const unknown = versions.filter((v) => !nexusId(v.archive))
    void each('file', unknown.length ? unknown : versions, (v) =>
      nexus.learn({ type: 'identify', variantId: v.id }),
    )
  }
  return (
    <form className="page" noValidate onSubmit={save}>
      <input
        className="t-small"
        type="text"
        placeholder={id ? nexusPageOf(id) : 'Link to its page'}
        aria-label="Link to its page on Nexus Mods"
        autoComplete="off"
        spellCheck={false}
        disabled={!!busy}
        value={link}
        onChange={(e) => setLink(e.currentTarget.value)}
      />
      <button className="at-use t-small" disabled={!!busy || !link.trim()}>
        Save
      </button>
      {busy === 'file' ? (
        <button type="button" className="at-use t-small" onClick={nexus.stop}>
          Stop
        </button>
      ) : (
        <button
          type="button"
          className="at-use t-small"
          {...hint(nexus.account ? 'Looks for this exact file on Nexus Mods' : SIGN_IN)}
          disabled={!nexus.account || !!busy}
          onClick={find}
        >
          Find
        </button>
      )}
      {error && (
        <p className="at-fail2 t-small" role="alert">
          {error}
        </p>
      )}
    </form>
  )
}
