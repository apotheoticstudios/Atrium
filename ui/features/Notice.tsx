import { useState } from 'react'
import { Icon } from '../icons'
import { Dialog } from './Dialog'

export type Note = {
  /** Nothing was done, it can go on anyway, or Atrium put it right by itself. */
  kind: 'cross' | 'warning' | 'check'
  title: string
  text: string
  /** The first is the way on. Never more than two. */
  actions?: { label: string; go: () => void }[]
  /** All files that the text is about, when it cannot name them all. */
  files?: string[]
}

const color = { cross: 'blocked', warning: 'warning', check: '' }

export function Notice({ note, close }: { note: Note; close: () => void }) {
  const [listed, setListed] = useState(false)
  const actions = [...(note.actions ?? [])]
  if (note.files) actions.push({ label: 'Show files', go: () => setListed(true) })
  return (
    <div
      className="at-note"
      role="alert"
      onKeyDown={(e) => {
        if (e.key === 'Escape' && !listed) close()
      }}
    >
      <span className={color[note.kind]}>
        <Icon name={note.kind} />
      </span>
      <div>
        <b className="t-strong">{note.title}</b>
        <p className="t-body">{note.text}</p>
        {actions.length > 0 && (
          <div className="row">
            {actions.map(({ label, go }, i) => (
              <button
                key={label}
                className={'at-btn t-strong' + (i ? '' : ' primary')}
                onClick={go}
              >
                {label}
              </button>
            ))}
          </div>
        )}
      </div>
      <button className="at-tool x" aria-label="Close" data-hint="Close" onClick={close}>
        <Icon name="cross" />
      </button>
      {listed && (
        <Dialog title={note.title} close={() => setListed(false)}>
          <ul className="at-facts at-paths">
            {note.files!.map((path) => (
              <li key={path} className="t-path">
                <span data-hint={path}>{path}</span>
              </li>
            ))}
          </ul>
          <footer>
            <button className="at-btn t-strong primary" onClick={() => setListed(false)}>
              Done
            </button>
          </footer>
        </Dialog>
      )}
    </div>
  )
}
