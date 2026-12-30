import { useId, useState, type KeyboardEvent, type ReactNode } from 'react'
import { Icon } from '../icons'
import { Dialog } from './Dialog'
import { hint } from './Hint'

/** The window of a tool: what there is at the left, the chosen one beside it, and one main button. */
export function Bench({
  title,
  rail,
  head,
  state,
  note,
  buttons,
  close,
  children,
}: {
  title: string
  /** Nothing as long as there is only one thing to show. */
  rail?: ReactNode
  /** Stands above the chosen one. */
  head?: ReactNode
  /** One line that says where the whole thing stands. */
  state: ReactNode
  /** What Atrium says or asks meanwhile. */
  note?: ReactNode
  /** The main one comes last. */
  buttons?: ReactNode
  close: () => void
  /** Without this, there is only the line and what can be done about it. */
  children?: ReactNode
}) {
  const leave = (
    <button className="at-btn t-strong quiet" onClick={close}>
      Close
    </button>
  )
  if (!children)
    return (
      <Dialog title={title} className="at-bench" close={close}>
        <div className="none">
          <p className="t-body" role="status">
            {state}
          </p>
          {buttons && <div className="row">{buttons}</div>}
        </div>
        {note}
        <footer>{leave}</footer>
      </Dialog>
    )
  return (
    <Dialog title={title} className="at-bench" close={close}>
      <div className={'at-logs body' + (rail ? '' : ' alone')}>
        {rail && <nav className="at-librail at-lograil">{rail}</nav>}
        <div>
          {head && <div className="at-tools at-logbar">{head}</div>}
          {children}
        </div>
      </div>
      {note}
      <footer>
        <p className="t-body" role="status">
          {state}
        </p>
        {leave}
        {buttons}
      </footer>
    </Dialog>
  )
}

/** The search above the lines at the left. */
export function Find({
  text,
  value,
  set,
}: {
  text: string
  value: string
  set: (value: string) => void
}) {
  return (
    <label className="find">
      <Icon name="search" />
      <input
        className="t-small"
        type="search"
        placeholder={text}
        aria-label={text}
        spellCheck={false}
        value={value}
        onChange={(e) => set(e.currentTarget.value)}
      />
    </label>
  )
}

export function Part({
  title,
  about,
  aside,
  children,
}: {
  title: string
  about?: ReactNode
  /** Stands at the end of the title. */
  aside?: ReactNode
  children?: ReactNode
}) {
  const id = useId()
  return (
    <section className="part" aria-labelledby={id}>
      <header>
        <h3 className="t-strong" id={id}>
          {title}
        </h3>
        {aside}
        {about && <p className="t-small muted">{about}</p>}
      </header>
      {children}
    </section>
  )
}

export type Tile = {
  value: string
  name: string
  /** What there is of it. */
  about?: string
  /** A picture above the name. */
  picture?: ReactNode
  /** Why it cannot be chosen. */
  off?: string
}
/** Things to choose from that are all there to see. `many` lets more than one count. */
export function Tiles({
  label,
  all,
  chosen,
  many = false,
  disabled,
  press,
}: {
  label: string
  all: Tile[]
  chosen: (value: string) => boolean
  many?: boolean
  disabled?: boolean
  press: (value: string) => void
}) {
  function onKeyDown(e: KeyboardEvent<HTMLDivElement>) {
    const step = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[e.key]
    if (!step) return
    const tiles = [...e.currentTarget.querySelectorAll<HTMLElement>('button:not(:disabled)')]
    const next = tiles.indexOf(document.activeElement as HTMLElement) + step
    tiles[(next + tiles.length) % tiles.length]?.focus()
    e.preventDefault()
  }
  return (
    <div
      className="tiles"
      role={many ? 'group' : 'radiogroup'}
      aria-label={label}
      onKeyDown={onKeyDown}
    >
      {all.map(({ value, name, about, picture, off }) => (
        <button
          key={value}
          role={many ? 'checkbox' : 'radio'}
          aria-checked={chosen(value)}
          disabled={disabled || (!!off && !chosen(value))}
          {...hint(off)}
          onClick={() => press(value)}
        >
          {picture}
          <span className="t-strong">{name}</span>
          {about && <span className="t-small muted">{about}</span>}
          {chosen(value) && <Icon name="check" />}
        </button>
      ))}
    </div>
  )
}

/** How many tiles there are at once before there is a search. */
export const FEW = 24
/** A part with tiles. If there are many, it shows some of them and finds the others. */
export function Choices({
  title,
  about,
  find,
  ...tiles
}: Parameters<typeof Tiles>[0] & {
  title: string
  about?: ReactNode
  /** What the search says that it finds. */
  find: string
}) {
  const [query, setQuery] = useState('')
  const { all, chosen } = tiles
  const wanted = query.trim().toLowerCase()
  const found = all.filter(({ name }) => name.toLowerCase().includes(wanted))
  // What is chosen can always be seen, and nothing moves when it is pressed.
  const some = found.filter((tile, i) => i < FEW || chosen(tile.value))
  return (
    <Part
      title={title}
      about={about}
      aside={all.length > FEW && <Find text={find} value={query} set={setQuery} />}
    >
      {some.length > 0 && <Tiles {...tiles} all={some} />}
      {(wanted || found.length > some.length) && (
        <p className="t-small muted more" aria-live="polite">
          {!some.length
            ? 'Nothing has this name.'
            : found.length > some.length &&
              `And ${(found.length - some.length).toLocaleString('en-US')} more. Search for a name to see them.`}
        </p>
      )}
    </Part>
  )
}

/** On or off, with the words that Atrium has for it everywhere. */
export function Switch({
  label,
  on,
  disabled,
  set,
}: {
  label: string
  on: boolean
  disabled?: boolean
  set: (on: boolean) => void
}) {
  return (
    <button
      className={(on ? 'at-state' : 'at-use') + ' t-small'}
      role="switch"
      aria-checked={on}
      aria-label={label}
      disabled={disabled}
      onClick={() => set(!on)}
    >
      {on ? 'On' : 'Off'}
    </button>
  )
}
