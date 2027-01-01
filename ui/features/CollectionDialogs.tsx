import { useEffect, useMemo, useState, type FormEvent, type ReactNode } from 'react'
import type { About, Collection, CollectionsApi, Member, Remark } from '../collections'
import { Icon } from '../icons'
import { useKept } from '../kept'
import type { Desk } from '../requests'
import type { LibraryApi, Offer, Profile, Target, Variant } from '../types'
import { isLive, setOf, type Leaving, type Own, type Shelf } from './collect'
import { Bar, Confirm, Dialog } from './Dialog'
import { failure } from './failure'
import { hint } from './Hint'
import { isMade } from './pairs'
import { count, list } from './words'

const MADE = 'Made by Atrium - '
const Wrong = ({ children }: { children: string }) =>
  children && (
    <p className="at-fail2 t-small" role="alert">
      {children}
    </p>
  )

/** Finds a collection by its address or in a file. The dialog of its installation comes next. */
export function AddCollection({
  shelf,
  library,
  receive,
  close,
}: {
  shelf: Shelf
  library: LibraryApi
  receive: (offers: Offer[]) => void
  close: () => void
}) {
  const [link, setLink] = useState('')
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  /** Files that are ordinary mods. */
  const [mods, setMods] = useState<Offer[]>([])
  const { work } = shelf
  async function find(e: FormEvent) {
    e.preventDefault()
    if (busy || !link.trim()) return
    setMods([])
    const set = setOf(link)
    if (!set) return setError('This is not the address of a collection. Copy it from its page.')
    setBusy(true)
    setError('')
    try {
      const { name } = (await shelf.details(set.slug, set.revision)).set
      const own = shelf.list?.find(({ key }) => key === set.slug.toLowerCase())
      close()
      shelf.ask({ name, ...set, own })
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
      <form noValidate onSubmit={(e) => void find(e)}>
        {work ? (
          <Bar stage={work.name} done={work.part} total={1} cancellable />
        ) : (
          <div className="at-form at-name">
            <label className="t-small" htmlFor="at-collink">
              Link
            </label>
            <input
              id="at-collink"
              className="t-body"
              placeholder="From its page on Nexus Mods"
              disabled={busy}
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
                Next
              </button>
            </>
          )}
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

/** Asks before an installation ends or a collection leaves the library. */
export function Remove({
  own,
  place,
  leaving,
  remove,
  close,
}: {
  own: Own
  /** The profile that it leaves, if one has it. */
  place: Profile | undefined
  leaving: (place: Profile) => Promise<Leaving>
  /** Takes these mods out of the profile, too. */
  remove: (place: Profile | undefined, mods: Leaving['go']) => Promise<void>
  close: () => void
}) {
  const [found, setFound] = useState<Leaving>()
  const [keep, setKeep] = useState(false)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  const live = isLive(own)
  const from = live ? undefined : place
  useEffect(() => {
    if (from) leaving(from).then(setFound, (err) => setError(failure(err).message))
  }, [])
  async function go() {
    setBusy(true)
    try {
      await remove(from, keep || !found ? new Set() : found.go)
      close()
    } catch (err) {
      setError(failure(err).message)
      setBusy(false)
    }
  }
  const leave = found?.go.size ?? 0
  const stay = found?.stay ?? 0
  const said = live
    ? 'Its open downloads are deleted. Mods that are installed stay in the library.'
    : !from
      ? 'Its mods stay in the library.'
      : !found
        ? ''
        : [
            keep || !leave
              ? `Its mods stay in ${from.name}.`
              : `${count(leave, 'mod')} ${leave === 1 ? 'leaves' : 'leave'} ${from.name}.`,
            !keep &&
              stay > 0 &&
              (stay === 1
                ? 'One stays, because another collection has it.'
                : `${stay.toLocaleString('en-US')} stay, because another collection has them.`),
            'The library keeps them all.',
            own.here?.pluginRules && 'Its rules for LOOT no longer count there.',
          ]
            .filter(Boolean)
            .join(' ')
  return (
    <Confirm
      title={
        live
          ? `Stop installing ${own.name}?`
          : from
            ? `Remove ${own.name} from ${from.name}?`
            : `Remove ${own.name}?`
      }
      action={live ? 'Stop installing' : 'Remove'}
      busy={busy || (!!from && !found)}
      error={error}
      more={
        leave > 0 && (
          <div className="at-clean at-keep">
            <button
              type="button"
              className="pickrow"
              role="checkbox"
              aria-checked={keep}
              disabled={busy}
              onClick={() => setKeep(!keep)}
            >
              <span className="tick">{keep && <Icon name="check" />}</span>
              <span className="t-body">Keep its mods in the profile</span>
            </button>
          </div>
        )
      }
      go={() => void go()}
      close={close}
    >
      {said}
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
  const made = unknown.filter(isMade).map(({ name }) => name)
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
                'Nexus Mods does not have these, or Atrium does not know it. Others have to find or make those that you leave out',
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
                  <span className="t-strong" data-hint={name}>
                    {name}
                  </span>
                  <span className="t-small muted">{version}</span>
                </button>
              )
            })}
          </div>
        )}
        {made.length > 0 && (
          <p className="t-small muted">
            {list(made)} can have files from your other mods. Only include what you may share.
          </p>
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
