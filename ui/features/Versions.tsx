import { useEffect, useState, type FormEvent } from 'react'
import { Icon } from '../icons'
import type { NexusDetails, NexusFile } from '../nexus'
import type { Profile, Variant } from '../types'
import { date } from './BrowseFilters'
import { Download, Get } from './Downloads'
import { failure } from './failure'
import { bytes, isFile, nexusId, nexusPageOf, pageId } from './format'
import { hint } from './Hint'
import type { Family } from './Library'
import { aboutFile, SIGN_IN, unfit, type Nexus, type NexusCache } from './nexus'
import { fitOf } from './skyrim'
import { Tool } from './Toolbar'
import { isProgram } from './programs'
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

const CURRENT = ['MAIN', 'UPDATE', 'OPTIONAL', 'MISCELLANEOUS']
const isCurrent = (file: NexusFile) => CURRENT.includes(file.category ?? '')
/** The main files first, and what is not current last. */
const rank = (file: NexusFile) => (isCurrent(file) ? CURRENT.indexOf(file.category!) : 9)
const newest = (a: NexusFile, b: NexusFile) => (b.date ?? 0) - (a.date ?? 0) || b.fileId - a.fileId

/** The name of a file without its own version, which many authors write into it. */
function stem({ name, version }: NexusFile) {
  const parts = /\d+(?:[._-]\d+)*/.exec(version ?? '')?.[0].split(/[._-]/)
  // One number alone can also be a part of the name, as in "Part 2".
  const own =
    parts &&
    `(?<![\\d._-])${parts.length > 1 ? 'v?' : 'v'}${parts.join('[ ._-]')}[a-d]?(?![a-z\\d])`
  const text = (name ?? '').toLowerCase()
  return (own ? text.replace(new RegExp(own), ' ') : text)
    .split(/[^\p{L}\p{N}]+/u)
    .join(' ')
    .trim()
}

/** Splits the files on a page of Nexus Mods into versions of the mod in the library and others. */
export function lineUp(versions: Variant[], all: NexusFile[]) {
  const has = (file: NexusFile) => versions.some((v) => isFile(v.archive, file))
  const groupOf = (file: NexusFile) => file.groupId ?? -file.fileId
  // One page can have several different mods. The group says which file replaces which.
  const groups = new Set(all.filter(has).map(groupOf))
  const live = new Set(all.filter(isCurrent).map(groupOf))
  // Authors also upload a version without saying what it replaces. Then the name has to do, but
  // two files that are both current are two mods.
  const stems = new Set(all.filter((f) => groups.has(groupOf(f))).map(stem))
  stems.delete('')
  const alike = new Set(all.filter((f) => stems.has(stem(f))).map(groupOf))
  const next = [...alike].filter((group) => live.has(group) && !groups.has(group))
  const known = [...groups].some((group) => live.has(group))
  for (const group of alike) if (!live.has(group)) groups.add(group)
  if (!known && next.length === 1) groups.add(next[0])
  // Nobody can download a removed file any more.
  const files = all.filter((f) => f.category !== 'REMOVED' && !has(f)).sort(newest)
  const own = files.filter((f) => groups.has(groupOf(f)))
  return {
    now: own.filter(isCurrent),
    old: own.filter((f) => !isCurrent(f)),
    others: files.filter((f) => !groups.has(groupOf(f))).sort((a, b) => rank(a) - rank(b)),
    unsure: !known && next.length !== 1,
  }
}

/** How many older versions, and how many other files, are there at first. */
const FEW = 5

/** The versions of a mod in the library and on Nexus Mods, to use, install or delete. */
export function Versions({
  mod,
  profile,
  profiles,
  about,
  nexus,
  use,
  remove,
}: {
  mod: Family
  /** The open one. */
  profile: Profile
  profiles: Profile[]
  about: About
  nexus: Nexus
  use: (version: Variant) => void
  remove?: (version: Variant) => void
}) {
  const [older, setOlder] = useState(false)
  const [open, setOpen] = useState<boolean>()
  const [every, setEvery] = useState(false)
  const [paging, setPaging] = useState(false)
  useEffect(() => {
    setOlder(false)
    setOpen(undefined)
    setEvery(false)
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
  const others = files?.others ?? []
  // Without a sure answer, the other files are the only lead.
  const showing = open ?? !!files?.unsure
  const facts = (file: NexusFile) =>
    [
      file.date && date(file.date * 1000),
      Number(file.sizeInBytes) && bytes(Number(file.sizeInBytes)),
    ]
      .filter(Boolean)
      .join(', ')
  const ours = versions.map((v) => {
    const file = details?.files.find((f) => isFile(v.archive, f))
    // One without a file on the page stands with the same number, or else at the top.
    const at = file ?? details?.files.find((f) => f.version === v.version)
    return { v, file, at: at?.date ?? Infinity, order: at?.fileId ?? Infinity }
  })
  const theirs = [...(files?.now ?? []), ...(files?.old.slice(0, older ? undefined : FEW) ?? [])]
  const rows = [
    ...ours,
    ...theirs.map((file) => ({ v: undefined, file, at: file.date ?? 0, order: file.fileId })),
  ].sort((a, b) => (a.at === b.at ? (a.order < b.order ? 1 : -1) : a.at < b.at ? 1 : -1))
  const hidden = (files?.old.length ?? 0) - FEW
  const offer = (file: NexusFile, version: string, as?: string) => (
    <Get
      nexus={nexus}
      said={'version ' + version}
      off={unfit(file)}
      wanted={{ id: id!, file: file.fileId, about: aboutFile(details!, file), as }}
    />
  )
  return (
    <>
      {(several || !library || nexus.api) && (
        <h3 className="t-small also">
          <span>{several || files ? 'Versions' : 'Version'}</span>
          {id && nexus.api && (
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
          <Download nexus={nexus} id={id} />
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
                  ? 'Checking Nexus Mods'
                  : gone
                    ? 'The author took this version down.'
                    : files.unsure
                      ? 'Nexus Mods does not say which of its files replaces yours.'
                      : 'Nothing newer'}
              </p>
            )
          )}
        </>
      )}
      {(several || !library || files) &&
        rows.map(({ v, file }) => {
          if (!v) {
            const version = file!.version || file!.name || file!.filename
            return (
              <div key={file!.fileId} className="v">
                <div className="w">
                  <span className="t-strong" data-hint={file!.name}>
                    {version}
                  </span>
                  {file === files!.now[0] && <span className="at-tag">Newest</span>}
                  <span className="t-small muted">
                    {fitOf(file!, details!.files, nexus.runtime) ? '' : 'For another Skyrim, '}
                    {facts(file!)}
                  </span>
                </div>
                {offer(file!, version, mod.id)}
              </div>
            )
          }
          // The open profile has its own mark.
          const names = profiles
            .filter((p) => p.id !== profile.id && used.get(p.id) === v)
            .map((p) => p.name)
          return (
            <div key={v.id} className={'v own' + (remove && several ? ' del' : '')}>
              <div className="w">
                <span className="t-strong">{v.version}</span>
                {files && <span className="at-tag">Installed</span>}
                {file && <span className="t-small muted">{facts(file)}</span>}
                {several && !library && names.length > 0 && (
                  <span className="t-small muted" data-hint={names.join('\n')}>
                    {list(names, 6)}
                  </span>
                )}
              </div>
              {v === chosen ? (
                <span className="have t-small muted">
                  <Icon name="check" />
                  In use
                </span>
              ) : (
                several &&
                !isProgram(v) && (
                  <button
                    className="at-use t-small"
                    aria-label={'Use version ' + v.version}
                    {...hint('Use it in ' + profile.name)}
                    onClick={() => use(v)}
                  >
                    Use
                  </button>
                )
              )}
              {remove && several && (
                <Tool label={'Delete version ' + v.version} onClick={() => remove(v)}>
                  Delete
                </Tool>
              )}
            </div>
          )
        })}
      {hidden > 0 && !older && (
        <button className="at-tool t-small all" onClick={() => setOlder(true)}>
          Show {hidden} older
        </button>
      )}
      {others.length > 0 && (
        <>
          <h3 className="t-small also">
            <span>Other files on its page</span>
            <button
              className="at-tool t-small"
              aria-label={(showing ? 'Hide' : 'Show') + ' other files'}
              aria-expanded={showing}
              onClick={() => setOpen(!showing)}
            >
              {showing ? 'Hide' : `Show ${others.length}`}
            </button>
          </h3>
          {showing &&
            others.slice(0, every ? undefined : FEW).map((file) => {
              const name = file.name ?? file.filename
              return (
                <div key={file.fileId} className="v">
                  <div className="w">
                    <span className="t-strong">{name}</span>
                    <span className="t-small muted">
                      {[file.version && 'Version ' + file.version, facts(file)]
                        .filter(Boolean)
                        .join(', ')}
                    </span>
                  </div>
                  {/* It can be another mod, so it does not take the place of this one. */}
                  {offer(file, `${file.version ?? ''} of ${name}`.trim())}
                </div>
              )
            })}
          {showing && !every && others.length > FEW && (
            <button className="at-tool t-small all" onClick={() => setEvery(true)}>
              Show {others.length - FEW} more
            </button>
          )}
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
