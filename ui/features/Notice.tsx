import { useEffect, useRef, useState } from 'react'
import { Icon, type IconName } from '../icons'
import { Dialog } from './Dialog'

export type Note = {
  /** Nothing was done, it can go on anyway, or Atrium put it right by itself. */
  kind: 'cross' | 'warning' | 'check'
  /** What it is about, in place of the mark for its kind. */
  icon?: IconName
  title: string
  text: string
  /** The first is the way on. Never more than two. */
  actions?: { label: string; go: () => void }[]
  /** All files that the text is about, when it cannot name them all. */
  files?: string[]
  /** What closing it means, if that is an answer. */
  close?: () => void
}

const color = { cross: 'blocked', warning: 'warning', check: '' }

export function Notice({ note, close }: { note: Note; close: () => void }) {
  const [listed, setListed] = useState(false)
  const actions = [...(note.actions ?? [])]
  if (note.files) actions.push({ label: 'Show files', go: () => setListed(true) })
  const own = useRef<HTMLDivElement>(null)
  // All went well and nothing is asked. In the window of a tool it takes the room of the page, so
  // it goes with the next press there.
  const passes = note.kind === 'check' && !actions.length && !note.close
  useEffect(() => {
    const page = own.current?.closest('.at-bench')?.querySelector('.body')
    if (!passes || !page) return
    // The keyboard moves a slider without a click.
    const types = ['click', 'change']
    for (const type of types) page.addEventListener(type, close)
    return () => types.forEach((type) => page.removeEventListener(type, close))
  }, [passes, close])
  return (
    <div
      ref={own}
      className="at-note"
      role="alert"
      onKeyDown={(e) => {
        if (e.key === 'Escape' && !listed) close()
      }}
    >
      <span className={color[note.kind]}>
        <Icon name={note.icon ?? note.kind} />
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
        <Names title={note.title} names={note.files!} mono close={() => setListed(false)} />
      )}
    </div>
  )
}

/** A dialog with everything that a text is about. */
export function Names({
  title,
  names,
  mono,
  close,
}: {
  title: string
  names: string[]
  /** They are paths. */
  mono: boolean
  close: () => void
}) {
  return (
    <Dialog title={title} close={close}>
      <ul className="at-facts at-paths">
        {names.map((name, i) => (
          <li key={i} className={mono ? 't-path' : 't-body'}>
            <span data-hint={name}>{name}</span>
          </li>
        ))}
      </ul>
      <footer>
        <button className="at-btn t-strong primary" onClick={close}>
          Done
        </button>
      </footer>
    </Dialog>
  )
}
