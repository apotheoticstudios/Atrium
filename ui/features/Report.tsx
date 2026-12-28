import { useEffect, useState } from 'react'
import { Icon } from '../icons'
import type { Desk, Part } from '../requests'
import type { Target } from '../types'
import { Dialog } from './Dialog'
import { failure } from './failure'

const NAMES: Record<string, string> = {
  'summary.txt': 'Summary',
  'mods.txt': 'Mods',
  'plugins.txt': 'Plugins',
  'settings.txt': 'INI settings',
  'run.txt': 'Start of Skyrim',
  'events.txt': 'What happened',
  'atrium.txt': 'Warnings of Atrium',
}

/** A report for somebody who helps. All of it is there to read, and only that is saved. */
export function SaveReport({
  desk,
  save,
  run,
  close,
}: {
  desk: Desk
  save: () => Promise<Target>
  /** The run of Skyrim or a tool that it is about. Otherwise it is the last start of Skyrim. */
  run?: number
  close: () => void
}) {
  const [parts, setParts] = useState<Part[]>()
  const [without, setWithout] = useState(new Set<string>())
  const [busy, setBusy] = useState(false)
  const [asked, setAsked] = useState(false)
  const [error, setError] = useState('')
  const [tries, setTries] = useState(0)
  useEffect(() => {
    let wanted = true
    setError('')
    save()
      .then((target) => desk.ask('report', { target, run: run ?? null }))
      .then(
        (parts) => wanted && setParts(parts),
        (err) => wanted && setError(failure(err).message),
      )
    return () => {
      wanted = false
    }
  }, [tries])
  const kept = parts?.filter(({ name }) => !without.has(name))
  async function go() {
    setBusy(true)
    setError('')
    try {
      await desk.ask('saveReport', { parts: kept })
      setAsked(true)
    } catch (err) {
      setError(failure(err).message)
    }
    setBusy(false)
  }
  return (
    <Dialog title="Save a report" className="at-report at-clean" locked={busy} close={close}>
      <div className="body" aria-busy={!parts && !error}>
        <div role="group" aria-label="Parts">
          {parts?.map(({ name }) => {
            const on = !without.has(name)
            return (
              <button
                key={name}
                className="pickrow"
                role="checkbox"
                aria-checked={on}
                disabled={busy}
                onClick={() => {
                  setWithout((old) => {
                    const next = new Set(old)
                    if (on) next.add(name)
                    else next.delete(name)
                    return next
                  })
                }}
              >
                <span className="tick">{on && <Icon name="check" />}</span>
                <span className="t-body" data-hint={NAMES[name] ?? name}>
                  {NAMES[name] ?? name}
                </span>
              </button>
            )
          })}
        </div>
        <div className="texts t-path" tabIndex={0} aria-label="The report">
          {kept?.map(({ name, text }) => (
            <section key={name}>
              <h3 className="t-path">{NAMES[name] ?? name}</h3>
              <pre>{text.trimEnd()}</pre>
            </section>
          ))}
        </div>
      </div>
      {error && (
        <p className="at-fail2 t-small" role="alert">
          {error}
        </p>
      )}
      <footer>
        <button className="at-btn t-strong quiet cancel" disabled={busy} onClick={close}>
          {asked ? 'Done' : 'Cancel'}
        </button>
        {!parts && error ? (
          <button className="at-btn t-strong primary" onClick={() => setTries((n) => n + 1)}>
            Try again
          </button>
        ) : (
          <button
            className="at-btn t-strong primary"
            disabled={busy || !kept?.length}
            onClick={() => void go()}
          >
            Save as
          </button>
        )}
      </footer>
    </Dialog>
  )
}
