import { useEffect, useState, type FormEvent } from 'react'
import type { Difference, Event } from '../history'
import type { Desk } from '../requests'
import type { Profile, Target, Workspace } from '../types'
import { Dialog } from './Dialog'
import { failure } from './failure'
import { differences, profileWords } from './history'
import type { Note } from './Notice'
import { list, moment } from './words'

/** Gives the present state of a profile a name, which also keeps it for good. */
export function BackUp({
  desk,
  profile,
  save,
  close,
}: {
  desk: Desk
  profile: Profile
  save: () => Promise<Target>
  /** Says whether there is a backup now. */
  close: (done: boolean) => void
}) {
  const [event, setEvent] = useState<Event>()
  const [name, setName] = useState('')
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  useEffect(() => {
    void save()
      .then(() => desk.ask('events', { query: states(profile.id, 1) }))
      .then(
        ([event]) => {
          setEvent(event)
          setName(event?.note ?? 'Backup of ' + moment(Date.now()))
        },
        (err) => setError(failure(err).message),
      )
  }, [])
  async function go(e: FormEvent) {
    e.preventDefault()
    if (busy || !event || !name.trim()) return
    setBusy(true)
    try {
      await desk.ask('setNote', { id: event.id, text: name })
      close(true)
    } catch (err) {
      setError(failure(err).message)
      setBusy(false)
    }
  }
  return (
    <Dialog title="Back up" className="at-prof gone" locked={busy} close={() => close(false)}>
      <form onSubmit={(e) => void go(e)}>
        <p className="t-body">Keeps the mods, rules and load order that {profile.name} has now.</p>
        <div className="at-form at-name">
          <label className="t-small" htmlFor="at-backup">
            Name
          </label>
          <input
            id="at-backup"
            className="t-body"
            maxLength={1000}
            autoComplete="off"
            spellCheck={false}
            value={name}
            onChange={(e) => setName(e.currentTarget.value)}
          />
          {error && (
            <p className="at-fail2 t-small" role="alert">
              {error}
            </p>
          )}
        </div>
        <footer>
          <button
            type="button"
            className="at-btn t-strong quiet cancel"
            disabled={busy}
            onClick={() => close(false)}
          >
            Cancel
          </button>
          <button className="at-btn t-strong primary" disabled={busy || !event || !name.trim()}>
            Back up
          </button>
        </footer>
      </form>
    </Dialog>
  )
}
const states = (profileId: string, limit: number) => ({ kinds: ['profile'], profileId, limit })

/** Brings back what a profile was set to at another time. */
export function Restore({
  desk,
  profile,
  save,
  load,
  tell,
  close,
}: {
  desk: Desk
  profile: Profile
  save: () => Promise<Target>
  load: (workspace: Workspace) => void
  tell: (note: Note) => void
  close: () => void
}) {
  const [events, setEvents] = useState<Event[]>()
  const [chosen, setChosen] = useState<number>()
  const [change, setChange] = useState<{ event: number; is: Difference }>()
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  const [tries, setTries] = useState(0)
  const fail = (err: unknown) => setError(failure(err).message)
  useEffect(() => {
    setError('')
    // shortcut: the last 1,000 changes, use `before` once somebody looks for older ones.
    void save()
      .then(() => desk.ask('events', { query: states(profile.id, 1000) }))
      .then(
        // A new name is no other state.
        (all) => setEvents(all.filter((event) => event.details.action !== 'renamed' || event.note)),
        fail,
      )
  }, [tries])
  useEffect(() => {
    if (chosen === undefined) return
    let wanted = true
    setError('')
    const [from, to] = [null, chosen].map((event) => ({ profileId: profile.id, event }))
    desk.ask('compareProfiles', { from, to }).then(
      (is) => wanted && setChange({ event: chosen, is }),
      (err) => wanted && fail(err),
    )
    return () => {
      wanted = false
    }
  }, [chosen])
  const lines = change && change.event === chosen ? differences(change.is) : undefined
  async function go() {
    setBusy(true)
    setError('')
    try {
      const moment = { profileId: profile.id, event: chosen! }
      const { workspace, missing, newer } = await desk.ask('restoreProfile', {
        target: await save(),
        moment,
      })
      load(workspace)
      close()
      const note = restored(missing, newer)
      if (note) tell(note)
    } catch (err) {
      fail(err)
      setBusy(false)
    }
  }
  const groups = [
    { title: 'Backups', all: events?.filter((event) => event.note) ?? [] },
    { title: 'Changes', all: events?.filter((event) => !event.note) ?? [] },
  ].filter(({ all }) => all.length)
  return (
    <Dialog title={'Restore ' + profile.name} className="at-restore" locked={busy} close={close}>
      <p className="t-body">Brings back the mods, rules and load order of another time.</p>
      <div className="list" role="radiogroup" aria-label="Moments" aria-busy={!events && !error}>
        {groups.map(({ title, all }) => (
          <div key={title} role="group" aria-label={title}>
            <b className="t-small muted">{title}</b>
            {all.map((event) => (
              <label key={event.id} className="at-moment">
                <input
                  type="radio"
                  name="at-moment"
                  className="sr"
                  disabled={busy}
                  checked={event.id === chosen}
                  onChange={() => setChosen(event.id)}
                />
                <span className="t-small muted">{moment(event.started)}</span>
                <span className="t-body" data-hint={event.note ?? profileWords(event)}>
                  {event.note ?? profileWords(event)}
                </span>
              </label>
            ))}
          </div>
        ))}
        {events && !groups.length && <p className="t-small muted">Nothing is recorded yet.</p>}
      </div>
      <Differences lines={lines} empty="This is what the profile has now." />
      {error && (
        <p className="at-fail2 t-small" role="alert">
          {error}
        </p>
      )}
      <footer>
        <button className="at-btn t-strong quiet cancel" disabled={busy} onClick={close}>
          Cancel
        </button>
        {error && !events ? (
          <button className="at-btn t-strong primary" onClick={() => setTries((n) => n + 1)}>
            Try again
          </button>
        ) : (
          <button
            className="at-btn t-strong primary"
            disabled={busy || !lines?.length}
            onClick={() => void go()}
          >
            Restore
          </button>
        )}
      </footer>
    </Dialog>
  )
}

/** What to tell about versions that the library no longer has. */
function restored(missing: string[], newer: string[]): Note | undefined {
  const [is, it] = newer.length === 1 ? ['is', 'the tool'] : ['are', 'the tools']
  const last = `The library only keeps the last output of a tool, so ${list(newer, 2)} ${is} newer than the rest. Run ${it} again if your mods were different then.`
  if (missing.length) {
    const text =
      'The library no longer has everything that this profile had then. Import it again, then restore once more.'
    return {
      kind: 'warning',
      title: 'Restored without ' + list(missing, 2),
      text: newer.length ? `${text} ${last}` : text,
      files: missing.length > 2 ? missing : undefined,
    }
  }
  if (newer.length) return { kind: 'warning', title: 'Restored with newer output', text: last }
}

export function Differences({
  lines,
  empty,
}: {
  lines: ReturnType<typeof differences> | undefined
  empty: string
}) {
  return (
    <ul className="at-facts at-differ" aria-label="Differences" tabIndex={0}>
      {lines?.map(({ label, names }) => (
        <li key={label} className="t-body">
          <span className="t-small muted">
            {label} {names.length.toLocaleString('en-US')}
          </span>
          <span data-hint={list(names, 20)}>{list(names)}</span>
        </li>
      ))}
      {lines && !lines.length && <li className="t-small muted">{empty}</li>}
    </ul>
  )
}
