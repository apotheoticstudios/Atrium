import { useState } from 'react'
import { Icon } from '../icons'
import type { Brought, Desk, Found } from '../requests'
import { Bar, Dialog } from './Dialog'
import { failure } from './failure'
import { bytes } from './format'
import { Long } from './RunReport'
import { useTask } from './task'
import { count } from './words'

const managers = { mo2: 'Mod Organizer 2', vortex: 'Vortex' }

/** Copies the mods and profiles of another manager into the library. */
export function BringOver({
  desk,
  save,
  done,
  refresh,
  lock,
  close,
}: {
  desk: Desk
  /** Saves what is open. */
  save: () => Promise<unknown>
  /** Takes the library with the new mods. */
  done: (workspace: Brought['workspace']) => void
  refresh: () => Promise<unknown>
  /** Keeps the window open. */
  lock: (on: boolean) => void
  close: () => void
}) {
  const task = useTask(desk)
  const { progress } = task
  const [found, setFound] = useState<Found>()
  const [without, setWithout] = useState(new Set<string>())
  const [brought, setBrought] = useState<Brought>()
  const [looking, setLooking] = useState(false)
  const [error, setError] = useState('')
  async function look() {
    setLooking(true)
    setError('')
    try {
      const next = await desk.ask('lookAtManager')
      if (next) {
        setFound(next)
        setWithout(new Set())
      }
    } catch (err) {
      setError(failure(err).message)
    }
    setLooking(false)
  }
  async function go({ profiles }: Found) {
    setError('')
    lock(true)
    try {
      await save()
      const wanted = profiles.filter((name) => !without.has(name))
      const result = await task.run(() => desk.ask('bringOver', { profiles: wanted }))
      done(result.workspace)
      setBrought(result)
    } catch (err) {
      const { code, message } = failure(err)
      setError(
        code === 'CANCELLED' ? 'Stopped. The mods that were copied stay in the library.' : message,
      )
      await refresh().catch(() => undefined)
    }
    lock(false)
  }
  return (
    <Dialog
      title={found ? 'Import from ' + managers[found.manager] : 'Import from another manager'}
      className="at-prof at-clean at-bring"
      locked={!!progress || looking}
      close={close}
    >
      {progress ? (
        <Bar {...progress} />
      ) : brought ? (
        <>
          <p className="t-body">
            Imported {count(brought.mods, 'mod')}.
            {brought.notes.length > 0 && ' Some things were left out.'}
          </p>
          {brought.notes.length > 0 && (
            <div className="list">
              <Long
                items={brought.notes}
                row={(note, i) => (
                  <li key={i} className="t-small">
                    {note}
                  </li>
                )}
              />
            </div>
          )}
        </>
      ) : found ? (
        <>
          <p className="t-body">
            Atrium copies {count(found.mods, 'mod')} with {bytes(found.bytes)}, so they take that
            space twice. Nothing changes in {managers[found.manager]}.
          </p>
          {found.manager === 'vortex' ? (
            <p className="t-body">They become a profile with what Vortex deployed last.</p>
          ) : (
            found.profiles.length > 0 && (
              <div className="list" role="group" aria-label="Profiles">
                {found.profiles.map((name) => {
                  const on = !without.has(name)
                  return (
                    <button
                      key={name}
                      className="pickrow"
                      role="checkbox"
                      aria-checked={on}
                      onClick={() =>
                        setWithout((old) => {
                          const next = new Set(old)
                          if (on) next.add(name)
                          else next.delete(name)
                          return next
                        })
                      }
                    >
                      <span className="tick">{on && <Icon name="check" />}</span>
                      <span className="t-body" data-hint={name}>
                        {name}
                      </span>
                    </button>
                  )
                })}
              </div>
            )
          )}
        </>
      ) : (
        <p className="t-body" aria-busy={looking}>
          {looking
            ? 'Waiting for the folder'
            : 'Choose the folder of a Mod Organizer 2 instance, or the staging folder of Vortex.'}
        </p>
      )}
      {error && (
        <p className="at-fail2 t-small" role="alert">
          {error}
        </p>
      )}
      <footer>
        {brought ? (
          <button className="at-btn t-strong primary" autoFocus onClick={close}>
            Done
          </button>
        ) : (
          <>
            <button
              className="at-btn t-strong quiet cancel"
              disabled={looking || (progress && (task.stopping || !progress.cancellable))}
              onClick={progress ? task.stop : close}
            >
              Cancel
            </button>
            {!progress && (
              <>
                {found && (
                  <button
                    className="at-btn t-strong"
                    disabled={looking}
                    onClick={() => void look()}
                  >
                    Other folder
                  </button>
                )}
                <button
                  className="at-btn t-strong primary"
                  disabled={looking || found?.mods === 0}
                  onClick={() => void (found ? go(found) : look())}
                >
                  {found ? 'Import' : 'Choose folder'}
                </button>
              </>
            )}
          </>
        )}
      </footer>
    </Dialog>
  )
}
