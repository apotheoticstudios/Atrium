import { useEffect, useState } from 'react'
import type { Damage, GameFiles, Verified } from '../history'
import type { Desk } from '../requests'
import { Bar, Dialog } from './Dialog'
import { failure } from './failure'
import { bytes } from './format'
import { Long } from './RunReport'
import { useTask } from './task'
import { count, fileName } from './words'

const places: Record<Damage['place'], [name: string, help: string]> = {
  blobs: ['Files of mods', 'The next deploy unpacks them again from the stored archives.'],
  archives: [
    'Stored archives',
    'Import these again. Until then, nothing can be repaired from them.',
  ],
  backups: ['Backups of replaced files', 'A purge cannot put these back.'],
  game: ['Deployed files', 'Something changed them. The next deploy asks what to do.'],
}

/** The name of the file stays when the path is too long. */
const Path = ({ path }: { path: string }) => (
  <span className="t-path cut" data-hint={path}>
    <span>{path.slice(0, -fileName(path).length)}</span>
    <span>{fileName(path)}</span>
  </span>
)

/** Reads everything again, and says what is damaged. */
export function CheckEvery({ desk, close }: { desk: Desk; close: () => void }) {
  const task = useTask(desk)
  const [found, setFound] = useState<Verified>()
  const [error, setError] = useState('')
  const { progress } = task
  async function go() {
    setError('')
    try {
      setFound(await task.run(() => desk.ask('verify')))
    } catch (err) {
      const { code, message } = failure(err)
      if (code !== 'CANCELLED') setError(message)
    }
  }
  return (
    <Dialog
      title="Check library files"
      className="at-prof at-checked"
      locked={!!progress}
      close={close}
    >
      {progress ? (
        <Bar {...progress} />
      ) : !found ? (
        <p className="t-body">
          Reads every file of the library and of the last deploy again. This can take many minutes.
        </p>
      ) : (
        <>
          <p className="t-body">
            {found.damaged.length
              ? `${count(found.damaged.length, 'file')} of ${found.files.toLocaleString('en-US')} ${found.damaged.length === 1 ? 'is' : 'are'} damaged.`
              : `Nothing is damaged. Atrium read ${count(found.files, 'file')} with ${bytes(found.bytes)}.`}
          </p>
          <div className="list">
            {(Object.keys(places) as Damage['place'][]).map((place) => {
              const own = found.damaged.filter((damage) => damage.place === place)
              const [name, help] = places[place]
              return (
                own.length > 0 && (
                  <section key={place} aria-label={name}>
                    <h3 className="t-small">{name}</h3>
                    <p className="t-small muted">{help}</p>
                    <Long
                      items={own}
                      row={({ name, missing, mods }, i) => (
                        <li key={i}>
                          <Path path={name} />
                          <span className="t-small muted" data-hint={mods.join(', ')}>
                            {missing ? 'Missing' : 'Changed'}
                            {mods.length > 0 && ', ' + mods.join(', ')}
                          </span>
                        </li>
                      )}
                    />
                  </section>
                )
              )
            })}
          </div>
        </>
      )}
      {error && (
        <p className="at-fail2 t-small" role="alert">
          {error}
        </p>
      )}
      <footer>
        {found ? (
          <button className="at-btn t-strong primary" autoFocus onClick={close}>
            Done
          </button>
        ) : (
          <>
            <button
              className="at-btn t-strong quiet cancel"
              disabled={progress && (task.stopping || !progress.cancellable)}
              onClick={progress ? task.stop : close}
            >
              Cancel
            </button>
            {!progress && (
              <button className="at-btn t-strong primary" onClick={() => void go()}>
                Check
              </button>
            )}
          </>
        )}
      </footer>
    </Dialog>
  )
}

/** Compares the folder of Skyrim with what Steam installed. */
export function CheckGame({ desk, close }: { desk: Desk; close: () => void }) {
  const [found, setFound] = useState<GameFiles>()
  const [error, setError] = useState('')
  useEffect(() => {
    let wanted = true
    desk.ask('checkGameFiles').then(
      (found) => wanted && setFound(found),
      (err) => wanted && setError(failure(err).message),
    )
    return () => {
      wanted = false
    }
  }, [desk])
  const wrong = found && found.missing.length + found.changed.length
  return (
    <Dialog title="Check Skyrim’s folder" className="at-prof at-checked" close={close}>
      {error ? (
        <p className="t-body" role="alert">
          {error}
        </p>
      ) : (
        <p className="t-body" aria-busy={!found}>
          {!found
            ? 'Comparing with the list of Steam'
            : wrong
              ? 'To repair these, open the properties of Skyrim in Steam and choose Installed files, then Verify.'
              : `All ${count(found.same, 'file')} are as large as in the list of Steam.`}
        </p>
      )}
      {!!wrong && (
        <div className="list">
          {(
            [
              ['Missing', found.missing],
              ['Another size', found.changed],
            ] as const
          ).map(
            ([name, files]) =>
              files.length > 0 && (
                <section key={name} aria-label={name}>
                  <h3 className="t-small">
                    {name} {files.length.toLocaleString('en-US')}
                  </h3>
                  <Long
                    items={files}
                    row={(file) => (
                      <li key={file} className="wide">
                        <Path path={file} />
                      </li>
                    )}
                  />
                </section>
              ),
          )}
        </div>
      )}
      <footer>
        <button className="at-btn t-strong primary" onClick={close}>
          Done
        </button>
      </footer>
    </Dialog>
  )
}
