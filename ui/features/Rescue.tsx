import { useEffect, useState } from 'react'
import type { Backup, Desk } from '../requests'
import { Copies } from './Backups'
import { Confirm } from './Dialog'
import { failure, type Failure } from './failure'
import { useTask } from './task'

/** Moves the library to a folder that the user chooses. */
export function MoveLibrary({
  desk,
  save,
  lock,
  close,
}: {
  desk: Desk
  /** Saves what is open, because Atrium restarts. */
  save: () => Promise<unknown>
  /** The window stays open until it is done. */
  lock: (on: boolean) => void
  close: () => void
}) {
  const task = useTask(desk)
  const [error, setError] = useState('')
  const [moved, setMoved] = useState(false)
  async function go() {
    setError('')
    lock(true)
    try {
      await save()
      const before = await desk.ask('libraryFolder')
      await task.run(() => desk.ask('moveLibrary'))
      setMoved((await desk.ask('libraryFolder')) !== before)
    } catch (err) {
      const { code, message } = failure(err)
      if (code !== 'CANCELLED') setError(message)
    }
    lock(false)
  }
  return (
    <Confirm
      title={moved ? 'Library moved' : 'Move library?'}
      action="Choose folder"
      error={error}
      busy={moved}
      task={task}
      go={() => void go()}
      close={close}
    >
      {moved
        ? 'Atrium restarts now.'
        : 'Choose a folder on the drive that you deploy to. Files that go to another drive are checked there, then Atrium restarts.'}
    </Confirm>
  )
}

/** When something else has to end first, no backup helps. */
const WAIT = ['DATABASE_LOCKED', 'LIBRARY_BUSY', 'BUSY']

/** In place of the app while the library does not open. */
export function Rescue({
  failed,
  desk,
  open,
}: {
  failed: Failure
  desk: Desk | undefined
  open: () => void
}) {
  const [backups, setBackups] = useState<Backup[]>([])
  const [error, setError] = useState('')
  const [busy, setBusy] = useState(false)
  const missing = failed.code === 'LIBRARY_MISSING'
  const damaged = !missing && !WAIT.includes(failed.code ?? '')
  useEffect(() => {
    setBackups([])
    if (damaged) desk?.backups().then(setBackups, () => undefined)
  }, [desk, failed, damaged])
  async function find() {
    setBusy(true)
    setError('')
    try {
      if (await desk!.find()) open()
    } catch (err) {
      setError(failure(err).message)
    }
    setBusy(false)
  }
  return (
    <div className="at-off" role="alert">
      <p className="t-body">{failed.message}</p>
      <div className="row">
        {missing && desk && (
          <button className="at-btn t-strong primary" disabled={busy} onClick={() => void find()}>
            Find library
          </button>
        )}
        <button
          className={'at-btn t-strong' + ((missing && desk) || backups.length ? '' : ' primary')}
          disabled={busy}
          onClick={open}
        >
          Try again
        </button>
      </div>
      {error && <p className="at-fail2 t-small">{error}</p>}
      {backups.length > 0 && (
        <section className="at-sheet at-copies" aria-label="Backups">
          <h2 className="t-small muted">Backups</h2>
          <Copies backups={backups} restore={desk!.restore} />
        </section>
      )}
    </div>
  )
}
