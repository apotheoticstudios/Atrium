import { useEffect, useState, type FormEvent } from 'react'
import { Icon } from '../icons'
import type { Profile } from '../types'
import { compared, type Choice, type Shelf } from './collect'
import { Dialog } from './Dialog'
import { failure } from './failure'
import { bytes } from './format'
import { hint } from './Hint'
import { SIGN_IN, type Nexus } from './nexus'
import { Differences } from './Restore'
import { Tool } from './Toolbar'
import { count, list } from './words'

/** What to know if a collection is made for other versions of Skyrim than the one here. */
export function mismatch(versions: string[], runtime: string | null | undefined) {
  // They have a fourth number, which is always 0.
  const own = versions.map((v) => v.replace(/^(\d+\.\d+\.\d+)\.0$/, '$1'))
  if (!runtime || !own.length || own.includes(runtime)) return ''
  return `Made for Skyrim ${list(own)}. You have ${runtime}.`
}

/** What a free account has to do before the website can send its files here. */
export const Links = ({ nexus }: { nexus: Nexus }) => (
  <div className="at-ask">
    <span className="t-small">The website cannot send files to Atrium yet.</span>
    <button
      type="button"
      className="at-use t-small"
      onClick={() => void nexus.act({ type: 'handleLinks', on: true })}
    >
      Turn on
    </button>
  </div>
)

/** The only questions before an installation: where it goes, and which optional mods. */
export function InstallCollection({
  shelf,
  nexus,
  profiles,
  runtime,
  settings,
}: {
  shelf: Shelf
  nexus: Nexus
  profiles: Profile[]
  /** The version of Skyrim here. */
  runtime: string | null | undefined
  settings: () => void
}) {
  const asked = shelf.asked!
  const places = asked.slug ? (asked.own?.here?.profiles ?? []) : []
  const update = places.length > 0
  const [choice, setChoice] = useState<Choice>()
  const [tries, setTries] = useState(0)
  /** Empty for a new one. */
  const [to, setTo] = useState('')
  const taken = (name: string) =>
    profiles.some((p) => p.name.toLowerCase() === name.trim().toLowerCase())
  const [name, setName] = useState(() => {
    const own = [...asked.name].slice(0, 56).join('').trim()
    let free = own
    for (let n = 2; taken(free); n++) free = `${own} ${n}`
    return free
  })
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  useEffect(() => {
    let wanted = true
    setError('')
    shelf.choice(asked).then(
      (choice) => wanted && setChoice(choice),
      (err) => wanted && setError(failure(err).message),
    )
    return () => {
      wanted = false
    }
  }, [tries])
  const close = () => shelf.ask(undefined)

  const mods = choice?.mods ?? []
  const optional = mods.filter((mod) => mod.optional)
  const fixed = mods.filter((mod) => !mod.optional && mod.on)
  const chosen = mods.filter((mod) => mod.on)
  const loads = chosen.filter((mod) => mod.loads).length
  const signedOut = nexus.account === null && (loads > 0 || (!!choice && !choice.collection))
  const wrong = update || to ? '' : taken(name) ? 'Another profile has this name.' : ''
  const off = !choice || busy || !!wrong || signedOut || (!update && !to && !name.trim())
  const all = optional.every((mod) => mod.on)
  const facts = [
    count(chosen.length, 'mod'),
    // Nexus Mods only knows the size of everything together.
    choice &&
      choice.bytes > 0 &&
      !update &&
      (optional.length ? 'up to ' : '') + bytes(choice.bytes),
  ]
  const turn = (keep: (at: number) => boolean) =>
    setChoice({ ...choice!, mods: mods.map((mod, at) => ({ ...mod, on: keep(at) })) })
  const warning = mismatch(choice?.versions ?? [], runtime)

  async function start(e: FormEvent) {
    e.preventDefault()
    if (off) return
    setBusy(true)
    setError('')
    const { collection, slug, revision } = choice
    try {
      await shelf.start({
        ...{ collection, slug, revision, name: choice.name },
        profile: update || !to ? null : to,
        newProfile: update || to ? null : name.trim(),
        without: mods.flatMap((mod) => (mod.on ? [] : mod.left)),
      })
      close()
    } catch (err) {
      setError(failure(err).message)
      setBusy(false)
    }
  }
  return (
    <Dialog
      title={(update ? 'Update ' : 'Install ') + asked.name}
      className="at-prof at-clean at-share at-getcol"
      locked={busy}
      close={close}
    >
      <form noValidate aria-busy={!choice && !error} onSubmit={(e) => void start(e)}>
        <div className="at-form">
          {update ? (
            <>
              <span className="label t-small">{places.length > 1 ? 'Profiles' : 'Profile'}</span>
              <span className="t-body">
                {list(profiles.filter(({ id }) => places.includes(id)).map((p) => p.name))}
              </span>
            </>
          ) : (
            <>
              <label className="t-small" htmlFor="at-colto">
                Profile
              </label>
              <select
                id="at-colto"
                className="t-body"
                disabled={busy}
                value={to}
                onChange={(e) => setTo(e.currentTarget.value)}
              >
                <option value="">New profile</option>
                {profiles.map(({ id, name }) => (
                  <option key={id} value={id}>
                    {name}
                  </option>
                ))}
              </select>
              {!to && (
                <>
                  <label className="t-small" htmlFor="at-colname">
                    Name
                  </label>
                  <input
                    id="at-colname"
                    className="t-body"
                    maxLength={60}
                    autoComplete="off"
                    spellCheck={false}
                    disabled={busy}
                    value={name}
                    onChange={(e) => setName(e.currentTarget.value)}
                  />
                </>
              )}
              {wrong && (
                <p className="at-fail2 t-small" role="alert">
                  {wrong}
                </p>
              )}
            </>
          )}
          <span className="label t-small">Mods</span>
          <span className="t-body">
            {choice ? facts.filter(Boolean).join(', ') : error ? '' : 'Asking Nexus Mods'}
          </span>
        </div>
        {warning && <p className="t-small warn">{warning}</p>}
        {choice?.old && update && (
          <Differences
            lines={compared(choice.old, mods)}
            empty="Both revisions have the same mods."
          />
        )}
        {(optional.length > 0 || (fixed.length > 0 && !update)) && (
          <div className="list" tabIndex={optional.length ? undefined : 0}>
            {optional.length > 0 && (
              <div role="group" aria-label="Optional mods">
                <h3 className="t-small also">
                  <span>Optional {optional.length.toLocaleString('en-US')}</span>
                  <Tool onClick={() => turn((at) => (mods[at].optional ? !all : mods[at].on))}>
                    {all ? 'Choose none' : 'Choose all'}
                  </Tool>
                </h3>
                {mods.map(
                  (mod, at) =>
                    mod.optional && (
                      <button
                        key={at}
                        type="button"
                        className="pickrow"
                        role="checkbox"
                        aria-checked={mod.on}
                        disabled={busy}
                        onClick={() => turn((i) => (i === at ? !mod.on : mods[i].on))}
                      >
                        <span className="tick">{mod.on && <Icon name="check" />}</span>
                        <span className="t-strong">{mod.name}</span>
                        <span className="t-small muted">{mod.version}</span>
                      </button>
                    ),
                )}
              </div>
            )}
            {fixed.length > 0 && !update && (
              <div role="group" aria-label="Required mods">
                <h3 className="t-small">Required {fixed.length.toLocaleString('en-US')}</h3>
                {fixed.map((mod, i) => (
                  <div key={i} className="fixed">
                    <span className="t-body">{mod.name}</span>
                    <span className="t-small muted">{mod.version}</span>
                  </div>
                ))}
              </div>
            )}
          </div>
        )}
        {signedOut ? (
          <div className="at-ask">
            <span className="t-small">Sign in to Nexus Mods to download its mods.</span>
            <button
              type="button"
              className="at-use t-small"
              onClick={() => {
                close()
                settings()
              }}
            >
              Open Settings
            </button>
          </div>
        ) : (
          shelf.free &&
          choice &&
          loads > 0 &&
          (nexus.arrives === false ? (
            <Links nexus={nexus} />
          ) : (
            <p className="t-small muted">
              Your account is free, so you press the download button on Nexus Mods for each mod.
              Atrium opens one page after the other.
            </p>
          ))
        )}
        {error && (
          <p className="at-fail2 t-small" role="alert">
            {error}
          </p>
        )}
        <footer>
          <button
            type="button"
            className="at-btn t-strong quiet cancel"
            disabled={busy}
            onClick={close}
          >
            Cancel
          </button>
          {error && !choice ? (
            <button
              type="button"
              className="at-btn t-strong primary"
              onClick={() => setTries(tries + 1)}
            >
              Try again
            </button>
          ) : (
            <button
              className="at-btn t-strong primary"
              disabled={off}
              {...hint(signedOut ? SIGN_IN : undefined)}
            >
              {update ? 'Update' : 'Install'}
            </button>
          )}
        </footer>
      </form>
    </Dialog>
  )
}
