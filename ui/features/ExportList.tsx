import { useEffect, useState } from 'react'
import type { Desk } from '../requests'
import type { Profile, Target } from '../types'
import { Dialog } from './Dialog'
import { failure } from './failure'
import { Copy } from './ModDetails'
import type { Note } from './Notice'
import { Tool } from './Toolbar'

const formats = { markdown: 'Text', csv: 'Table', json: 'JSON' }
type Format = keyof typeof formats

/** The mod list of a profile as text, to copy it or save it as a file. */
export function ExportList({
  desk,
  profile,
  save,
  tell,
  close,
}: {
  desk: Desk
  profile: Profile
  /** Saves what is open and says what the revision of this profile is. */
  save: () => Promise<Target>
  tell: (note: Note) => void
  close: () => void
}) {
  const [format, setFormat] = useState<Format>('markdown')
  const [text, setText] = useState<string>()
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  const [tries, setTries] = useState(0)
  useEffect(() => {
    let wanted = true
    setText(undefined)
    setError('')
    save()
      .then((target) => desk.ask('listText', { target, format }))
      .then(
        (text) => wanted && setText(text),
        (err) => wanted && setError(failure(err).message),
      )
    return () => {
      wanted = false
    }
  }, [desk, format, tries])
  async function store() {
    setBusy(true)
    setError('')
    try {
      if (await desk.ask('saveList', { target: await save(), format })) {
        tell({ kind: 'check', title: 'Saved the mod list', text: profile.name })
        return close()
      }
    } catch (err) {
      setError(failure(err).message)
    }
    setBusy(false)
  }
  return (
    <Dialog title={'Mod list of ' + profile.name} className="at-export" locked={busy} close={close}>
      <div className="at-formats" role="group" aria-label="Format">
        {(Object.keys(formats) as Format[]).map((key) => (
          <Tool key={key} pressed={key === format} disabled={busy} onClick={() => setFormat(key)}>
            {formats[key]}
          </Tool>
        ))}
      </div>
      <pre className="t-path" tabIndex={0} aria-label="Mod list" aria-busy={text === undefined}>
        {text ?? (error ? '' : 'Reading')}
        {text === '' && 'This profile has no mods.'}
      </pre>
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
          Close
        </button>
        {text && <Copy key={format} text={text} title="" className="at-btn t-strong" />}
        {text === undefined && error ? (
          <button className="at-btn t-strong primary" onClick={() => setTries((n) => n + 1)}>
            Try again
          </button>
        ) : (
          <button
            type="button"
            className="at-btn t-strong primary"
            disabled={busy || !text}
            onClick={() => void store()}
          >
            Save as
          </button>
        )}
      </footer>
    </Dialog>
  )
}
