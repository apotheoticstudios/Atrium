import { useState } from 'react'
import type { Backup } from '../requests'
import { Confirm } from './Dialog'
import { failure } from './failure'
import { bytes } from './format'
import { moment } from './words'

/** Copies of the catalogue. Atrium restarts with the one that the person restores. */
export function Copies({
  backups,
  deployed,
  restore,
}: {
  backups: Backup[]
  /** Mods are in the folder now. */
  deployed?: boolean
  restore: (name: string) => Promise<unknown>
}) {
  const [chosen, setChosen] = useState<Backup>()
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  async function go({ name }: Backup) {
    setBusy(true)
    setError('')
    try {
      // Atrium restarts, so this window has nothing else to do.
      await restore(name)
    } catch (err) {
      setError(failure(err).message)
      setBusy(false)
    }
  }
  return (
    <>
      <ul>
        {backups.map((backup) => (
          <li key={backup.name}>
            <span className="t-strong">{moment(backup.time)}</span>
            <span className="t-small muted">
              {bytes(backup.bytes)}
              {backup.update && ', from before an update'}
            </span>
            <button
              type="button"
              className="at-use t-small"
              aria-label={'Restore ' + moment(backup.time)}
              onClick={() => {
                setError('')
                setChosen(backup)
              }}
            >
              Restore
            </button>
          </li>
        ))}
      </ul>
      {chosen && (
        <Confirm
          title="Restore this backup?"
          action="Restore"
          busy={busy}
          error={error}
          go={() => void go(chosen)}
          close={() => setChosen(undefined)}
        >
          Atrium restarts with your mods and profiles as they were on {moment(chosen.time)}. What
          changed after that is lost. The present catalogue stays next to it.
          {deployed &&
            ' If you deployed after this backup, purge first. Otherwise those files stay in the folder.'}
        </Confirm>
      )}
    </>
  )
}
