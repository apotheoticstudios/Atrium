import { useEffect, useMemo, useState, type FormEvent, type ReactNode } from 'react'
import type {
  About,
  Collection,
  CollectionsApi,
  Comparison,
  Member,
  Place,
  Remark,
  Used,
} from '../collections'
import { Icon } from '../icons'
import { useKept } from '../kept'
import type { Desk } from '../requests'
import type { LibraryApi, Offer, Profile, Target, Variant, Workspace } from '../types'
import { compared, related, type Collections, type Has } from './collect'
import { Bar, Confirm, Dialog } from './Dialog'
import { failure } from './failure'
import { SIGN_IN, type Nexus } from './nexus'
import { hint } from './Hint'
import { Differences } from './Restore'
import { count } from './words'

const MADE = 'Made by Atrium - '
const Wrong = ({ children }: { children: string }) =>
  children && (
    <p className="at-fail2 t-small" role="alert">
      {children}
    </p>
  )

/** Gets a collection from Nexus Mods, or from files. */
export function AddCollection({
  shelf,
  library,
  nexus,
  receive,
  close,
}: {
  shelf: Collections
  library: LibraryApi
  nexus: Nexus
  receive: (offers: Offer[]) => void
  close: () => void
}) {
  const [link, setLink] = useState('')
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  /** Files that are ordinary mods. */
  const [mods, setMods] = useState<Offer[]>([])
  const { work } = shelf
  async function download(e: FormEvent) {
    e.preventDefault()
    if (busy || !link.trim()) return
    setMods([])
    if (!/\/collections\/\w/i.test(link))
      return setError('This is not the address of a collection. Copy it from its page.')
    setBusy(true)
    setError('')
    try {
      await nexus.api!.act({ type: 'openLink', link })
      close()
    } catch (err) {
      setError(failure(err).message)
      setBusy(false)
    }
  }
  async function choose() {
    setError('')
    setMods([])
    try {
      const offers = await library.choose()
      if (!offers.length) return
      const { mods, error } = await shelf.add(offers)
      setMods(mods)
      setError(error)
      if (!error) close()
    } catch (err) {
      setError(failure(err).message)
    }
  }
  return (
    <Dialog title="Add collection" className="at-prof" locked={busy || !!work} close={close}>
      <form noValidate onSubmit={(e) => void download(e)}>
        {work ? (
          <Bar stage={work.name} done={work.done + work.part} total={work.total} cancellable />
        ) : (
          <div className="at-form at-name">
            <label className="t-small" htmlFor="at-collink">
              Address
            </label>
            <input
              id="at-collink"
              className="t-body"
              placeholder={nexus.account ? 'From its page on Nexus Mods' : SIGN_IN}
              disabled={busy || !nexus.account}
              autoComplete="off"
              spellCheck={false}
              value={link}
              onChange={(e) => setLink(e.currentTarget.value)}
            />
            <Wrong>{error}</Wrong>
          </div>
        )}
        <footer>
          <button
            type="button"
            className="at-btn t-strong quiet cancel"
            disabled={busy || work?.stopping}
            onClick={work ? shelf.stop : close}
          >
            Cancel
          </button>
          {!work && (
            <>
              {mods.length > 0 ? (
                <button
                  type="button"
                  className="at-btn t-strong"
                  onClick={() => {
                    close()
                    receive(mods)
                  }}
                >
                  Import as {mods.length === 1 ? 'a mod' : 'mods'}
                </button>
              ) : (
                <button
                  type="button"
                  className="at-btn t-strong"
                  disabled={busy}
                  onClick={() => void choose()}
                >
                  Choose file
                </button>
              )}
              <button className="at-btn t-strong primary" disabled={busy || !link.trim()}>
                Download
              </button>
            </>
          )}
        </footer>
      </form>
    </Dialog>
  )
}

/** Puts a collection into a profile, or updates one that has another revision of it. */
export function UseCollection({
  desk,
  profiles,
  all,
  own,
  start,
  mods,
  reload,
  close,
}: {
  desk: Desk
  profiles: Profile[]
  all: Collection[]
  own: Collection
  start: string | undefined
  /** Its mods, and how this profile has them. */
  mods: (profileId: string | undefined) => (Member & { has: Has | undefined })[] | undefined
  reload: () => Promise<Workspace>
  close: (used?: Used, profileId?: string) => void
}) {
  /** Empty for a new one. */
  const [to, setTo] = useState(
    () => start ?? profiles.find(({ id }) => !own.profiles.includes(id))?.id ?? '',
  )
  const [name, setName] = useState(() => [...own.info.name].slice(0, 64).join(''))
  const [change, setChange] = useState<{ to: string; is: Comparison }>()
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  const old = all.find((c) => c !== own && c.profiles.includes(to) && related(c, own))
  useEffect(() => {
    if (!old) return
    let wanted = true
    desk.ask('compareCollections', { old: old.id, new: own.id }).then(
      (is) => wanted && setChange({ to, is }),
      (err) => wanted && setError(failure(err).message),
    )
    return () => {
      wanted = false
    }
  }, [desk, old?.id, own.id, to])
  const taken =
    !to && profiles.some((p) => p.name.toLowerCase() === name.trim().toLowerCase())
      ? 'Another profile has this name.'
      : ''
  const list = mods(to || undefined) ?? []
  const lacking = list.filter((mod) => mod.state !== 'installed' && !mod.optional).length
  const turned = list.filter((mod) => mod.has === 'other').length
  const facts = [
    count(own.installed, 'mod'),
    lacking && `${lacking} not installed`,
    !old && turned && `${turned} in another version, which stays`,
  ]
  async function go(e: FormEvent) {
    e.preventDefault()
    if (busy || taken || (!to && !name.trim())) return
    setBusy(true)
    setError('')
    try {
      const { profiles } = await reload()
      let place: Place = { type: 'new', name }
      if (to) {
        const { id, revision } = profiles.find((p) => p.id === to)!
        place = { type: 'profile', target: { id, revision } }
      }
      const used = await desk.ask('useCollection', { id: own.id, place })
      close(used, used.workspace.selectedId!)
    } catch (err) {
      setError(failure(err).message)
      setBusy(false)
    }
  }
  return (
    <Dialog
      title={(old ? 'Update to ' : 'Use ') + own.info.name}
      className="at-prof at-colin"
      locked={busy}
      close={() => close()}
    >
      <form noValidate onSubmit={(e) => void go(e)}>
        <div className="at-form">
          <label className="t-small" htmlFor={to ? 'at-colto' : 'at-colname'}>
            Profile
          </label>
          <div className="to">
            {to ? (
              <select
                id="at-colto"
                className="t-body"
                disabled={busy}
                value={to}
                onChange={(e) => setTo(e.currentTarget.value)}
              >
                {profiles.map(({ id, name }) => (
                  <option key={id} value={id}>
                    {name}
                  </option>
                ))}
              </select>
            ) : (
              <input
                id="at-colname"
                className="t-body"
                maxLength={64}
                autoComplete="off"
                spellCheck={false}
                disabled={busy}
                value={name}
                onChange={(e) => setName(e.currentTarget.value)}
              />
            )}
            <button
              type="button"
              className="at-btn t-strong"
              disabled={busy}
              onClick={() => setTo(to ? '' : profiles[0].id)}
            >
              {to ? 'New profile' : 'Existing'}
            </button>
          </div>
          <span className="label t-small">Mods</span>
          <span className="t-body">{facts.filter(Boolean).join(', ')}</span>
          <Wrong>{error || taken}</Wrong>
        </div>
        {old && (
          <Differences
            lines={change?.to === to ? compared(change.is) : undefined}
            empty="Both revisions have the same mods."
          />
        )}
        <footer>
          <button
            type="button"
            className="at-btn t-strong quiet cancel"
            disabled={busy}
            onClick={() => close()}
          >
            Cancel
          </button>
          <button
            className="at-btn t-strong primary"
            disabled={busy || !!taken || (!to && !name.trim())}
          >
            {old || (to && own.profiles.includes(to)) ? 'Update' : 'Use'}
          </button>
        </footer>
      </form>
    </Dialog>
  )
}

/** Lets a mod in the library stand for one of a collection. */
export function Stand({
  desk,
  variants,
  own,
  mod,
  close,
}: {
  desk: Desk
  variants: Map<string, Variant>
  own: Collection
  mod: Member & { at: number }
  close: (done?: boolean) => void
}) {
  const all = useMemo(
    () => [...variants.values()].sort((a, b) => a.name.localeCompare(b.name)),
    [variants],
  )
  const same = all.find((v) => v.name.toLowerCase() === mod.name.toLowerCase())
  const [version, setVersion] = useState((same ?? all[0]).id)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  async function go() {
    setBusy(true)
    try {
      await desk.ask('setCollected', { id: own.id, position: mod.at, version })
      close(true)
    } catch (err) {
      setError(failure(err).message)
      setBusy(false)
    }
  }
  return (
    <Dialog title={'Choose ' + mod.name} className="at-prof" locked={busy} close={() => close()}>
      <form
        onSubmit={(e) => {
          e.preventDefault()
          void go()
        }}
      >
        <div className="at-form">
          <label className="t-small" htmlFor="at-stand">
            Mod
          </label>
          <select
            id="at-stand"
            className="t-body"
            value={version}
            onChange={(e) => setVersion(e.currentTarget.value)}
          >
            {all.map((v) => (
              <option key={v.id} value={v.id}>
                {v.name} {v.version}
              </option>
            ))}
          </select>
          <Wrong>{error}</Wrong>
        </div>
        <footer>
          <button
            type="button"
            className="at-btn t-strong quiet cancel"
            disabled={busy}
            onClick={() => close()}
          >
            Cancel
          </button>
          <button className="at-btn t-strong primary" disabled={busy}>
            Use this mod
          </button>
        </footer>
      </form>
    </Dialog>
  )
}

export function Remove({
  desk,
  own,
  close,
}: {
  desk: Desk
  own: Collection
  close: (done?: boolean) => void
}) {
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  async function go() {
    setBusy(true)
    try {
      await desk.ask('removeCollection', { id: own.id })
      close(true)
    } catch (err) {
      setError(failure(err).message)
      setBusy(false)
    }
  }
  return (
    <Confirm
      title={`Remove ${own.info.name}?`}
      action="Remove"
      busy={busy}
      error={error}
      go={() => void go()}
      close={() => close()}
    >
      Its mods stay in the library and in your profiles. Its rules for LOOT no longer count.
    </Confirm>
  )
}

/** Saves the open profile as a collection for others. */
export function Share({
  api,
  profile,
  variants,
  save,
  close,
}: {
  api: CollectionsApi
  profile: Profile
  variants: Map<string, Variant>
  save: () => Promise<Target>
  /** Says what to know about the file, if there is one. */
  close: (said?: Remark[]) => void
}) {
  const [author, setAuthor] = useKept('author', '')
  const [about, setAbout] = useState<Omit<About, 'author'>>(() => ({
    name: [...profile.name].slice(0, 36).join(''),
    description: '',
    installInstructions: '',
    bundled: [],
  }))
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  // Others can get everything else on their own. What Atrium made itself is always included.
  const unknown = profile.rows
    .filter((row) => row.enabled)
    .map((row) => variants.get(row.variantId)!)
    .filter(({ archive }) => !archive?.nexus?.fileId && !archive?.filename.startsWith(MADE))
  async function go(e: FormEvent) {
    e.preventDefault()
    if (busy) return
    setBusy(true)
    setError('')
    try {
      const said = await api.save(await save(), { ...about, author })
      if (said) return close(said)
    } catch (err) {
      setError(failure(err).message)
    }
    setBusy(false)
  }
  const field = (label: string, input: (id: string) => ReactNode) => {
    const id = 'at-share-' + label
    return (
      <>
        <label className="t-small" htmlFor={id}>
          {label}
        </label>
        {input(id)}
      </>
    )
  }
  const area = (key: 'description' | 'installInstructions') => (id: string) => (
    <textarea
      id={id}
      className="t-body"
      rows={3}
      maxLength={20_000}
      value={about[key]}
      onChange={(e) => setAbout({ ...about, [key]: e.currentTarget.value })}
    />
  )
  const line = (value: string, most: number, set: (text: string) => void) => (id: string) => (
    <input
      id={id}
      className="t-body"
      maxLength={most}
      autoComplete="off"
      spellCheck={false}
      value={value}
      onChange={(e) => set(e.currentTarget.value)}
    />
  )
  return (
    <Dialog
      title={'Export ' + profile.name}
      className="at-prof at-clean at-share"
      locked={busy}
      close={() => close()}
    >
      <form noValidate onSubmit={(e) => void go(e)}>
        <div className="at-form">
          {field(
            'Name',
            line(about.name, 36, (name) => setAbout({ ...about, name })),
          )}
          {field('Author', line(author, 80, setAuthor))}
          {field('Description', area('description'))}
          {field('Instructions', area('installInstructions'))}
        </div>
        {unknown.length > 0 && (
          <div className="list" role="group" aria-label="Files to include">
            <h3
              className="t-small"
              {...hint(
                'Atrium does not know which files on Nexus Mods these are. Others have to find the ones that you do not include',
              )}
            >
              Files to include
            </h3>
            {unknown.map(({ id, name, version }) => {
              const on = about.bundled.includes(id)
              return (
                <button
                  key={id}
                  type="button"
                  className="pickrow"
                  role="checkbox"
                  aria-checked={on}
                  disabled={busy}
                  onClick={() =>
                    setAbout({
                      ...about,
                      bundled: on
                        ? about.bundled.filter((other) => other !== id)
                        : [...about.bundled, id],
                    })
                  }
                >
                  <span className="tick">{on && <Icon name="check" />}</span>
                  <span className="t-strong">{name}</span>
                  <span className="t-small muted">{version}</span>
                  <span />
                </button>
              )
            })}
          </div>
        )}
        <Wrong>{error}</Wrong>
        <footer>
          <button
            type="button"
            className="at-btn t-strong quiet cancel"
            disabled={busy}
            onClick={() => close()}
          >
            Cancel
          </button>
          <button
            className="at-btn t-strong primary"
            disabled={busy || about.name.trim().length < 3}
            {...hint(
              about.name.trim().length < 3 ? 'The name needs at least 3 characters' : undefined,
            )}
          >
            Save file
          </button>
        </footer>
      </form>
    </Dialog>
  )
}

/** Everything that somebody should know after Atrium did something. */
export function Remarks({
  title,
  all,
  close,
}: {
  title: string
  all: Remark[]
  close: () => void
}) {
  return (
    <Dialog title={title} className="at-prof at-says" close={close}>
      <div className="list" tabIndex={0}>
        {all.map(({ message, names }) => (
          <section key={message}>
            <p className="t-body">{message}</p>
            {names.map((name, i) => (
              <p key={i} className="t-small muted">
                {name}
              </p>
            ))}
          </section>
        ))}
      </div>
      <footer>
        <button className="at-btn t-strong primary" onClick={close}>
          Done
        </button>
      </footer>
    </Dialog>
  )
}
