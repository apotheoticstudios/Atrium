import {
  useEffect,
  useId,
  useRef,
  useState,
  type KeyboardEvent,
  type ReactNode,
  type RefCallback,
} from 'react'
import { Arrow, Icon, type IconName } from '../icons'
import { useWaiting } from '../waiting'
import { Dialog } from './Dialog'
import { Track } from './Downloads'
import { same } from './dress'
import { hint } from './Hint'
import { isFound } from './words'

/** The window of a tool: what there is at the left, the chosen one beside it, and one main button. */
export function Bench({
  title,
  rail,
  head,
  state,
  works = false,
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
  /** Something goes on now. If anybody knows how far it is, that is its percentage. */
  works?: number | boolean
  /** What Atrium says or asks meanwhile. */
  note?: ReactNode
  /** The main one comes last. */
  buttons?: ReactNode
  close: () => void
  /** Without this, there is only the line and what can be done about it. */
  children?: ReactNode
}) {
  const main = useRef<HTMLDivElement>(null)
  const last = useRef<Element>(null)
  /** The line of a list that it was in. */
  const place = useRef<Element>(null)
  useEffect(() => {
    const keep = (e: FocusEvent) => {
      last.current = e.target as Element
      place.current = last.current.closest('li')
    }
    document.addEventListener('focusin', keep)
    return () => document.removeEventListener('focusin', keep)
  }, [])
  useEffect(() => {
    // A press can take its own button away. The keyboard then goes on in the same line, or else beside the list.
    if (document.activeElement !== document.body || last.current?.isConnected !== false) return
    const line = place.current?.isConnected ? place.current : undefined
    const next = line?.querySelector<HTMLElement>(':is(input, select, button):not(:disabled)')
    ;(next ?? main.current)?.focus({ preventScroll: true })
  })
  // It goes on by itself after that.
  const waiting = useWaiting(title)
  const at = waiting ? (waiting.at ?? true) : works
  const bar = at !== false && <Track name="Progress" at={at === true ? undefined : at} />
  const line = (
    <p className="t-body" role="status">
      {waiting?.text ?? state}
    </p>
  )
  return (
    <Dialog title={title} className="at-bench" close={close}>
      {children ? (
        <div className={'at-logs body' + (rail ? '' : ' alone')}>
          {rail && <nav className="at-librail at-lograil">{rail}</nav>}
          <div ref={main} tabIndex={-1}>
            {head && <div className="at-tools at-logbar">{head}</div>}
            {children}
          </div>
        </div>
      ) : (
        <div className="none">
          {line}
          {bar}
          {works === true && !waiting && (
            <p className="t-small muted at-late">This can take longer with many mods.</p>
          )}
          {buttons && <div className="row">{buttons}</div>}
        </div>
      )}
      {note}
      {children && bar}
      <footer>
        {children && line}
        <button className="at-btn t-strong quiet" onClick={close}>
          Close
        </button>
        {children && buttons}
      </footer>
    </Dialog>
  )
}

/** The buttons of a window that makes a mod by the rules of the user. */
export function Acts<Rules>({
  maker: { is, looking, error, saving, rules, choose, undo, again, save },
  none,
  off,
  deploy,
  supply,
  first,
  idle,
}: {
  maker: {
    is?: { needed: boolean; saved: Rules | null }
    looking: boolean
    error: string
    saving: boolean
    rules: Rules
    choose: (rules: Rules) => void
    undo?: () => void
    again: () => void
    save: () => void
  }
  none: Rules
  /** Without anything else, what was chosen changes nothing, so there is nothing to undo. */
  idle?: boolean
  /** Why nothing can be saved or deployed now. */
  off?: string
  /** Puts the profile into the game first. It is there already without this. */
  deploy?: () => void
  /** The way to a mod without which nothing would change in the game. */
  supply?: ReactNode
  /** The one press that is enough for most, as long as there are no rules. */
  first?: { name: string; off?: boolean; go: () => void }
}) {
  if (deploy)
    return (
      <button
        className="at-btn t-strong primary"
        aria-disabled={!!off || undefined}
        {...hint(off)}
        onClick={off ? undefined : deploy}
      >
        Deploy
      </button>
    )
  if (!is)
    return (
      error && (
        <>
          {/* The list itself can be what the program refuses. */}
          {!same(rules, none) && (
            <button className="at-btn t-strong" onClick={() => choose(none)}>
              Clear the list
            </button>
          )}
          <button className="at-btn t-strong primary" onClick={again}>
            Try again
          </button>
        </>
      )
    )
  return (
    <>
      {!idle && undo && (
        <button className="at-btn t-strong" disabled={saving} onClick={undo}>
          Undo changes
        </button>
      )}
      {!is.needed && first && (
        <button
          className={'at-btn t-strong' + (supply ? '' : ' primary')}
          disabled={saving || first.off}
          onClick={first.go}
        >
          {first.name}
        </button>
      )}
      {supply ||
        (is.needed && (
          <button
            className="at-btn t-strong primary"
            disabled={saving || looking}
            aria-disabled={!!off || undefined}
            {...hint(off)}
            onClick={off ? undefined : save}
          >
            Save and deploy
          </button>
        ))}
    </>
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

/** From one thing to the page that it was opened from. */
export const Back = ({ to, go }: { to: string; go: () => void }) => (
  <button className="at-btn t-small bk" {...hint(`Back to ${to}`)} onClick={go}>
    <Arrow />
    Back
  </button>
)

export function Part({
  title,
  icon,
  about,
  aside,
  children,
}: {
  title: string
  icon?: IconName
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
          {icon && <Icon name={icon} />}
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
  /** What else the search finds it by. */
  words?: string
  /** A picture beside the name, or above it if they are large. */
  picture?: ReactNode
  /** Shows it from all sides. */
  turn?: () => void
  /** What else can be done with it, below it. Only if they are large. */
  more?: ReactNode
  /** Why it cannot be chosen. */
  off?: string
}
/** What the button for 3D does. */
export const TURN = 'Turn it around in 3D'
/** Things to choose from that are all there to see. `many` lets more than one count. */
export function Tiles({
  label,
  all,
  chosen,
  many = false,
  large = false,
  small = false,
  disabled,
  press,
}: {
  label: string
  all: Tile[]
  chosen: (value: string) => boolean
  many?: boolean
  /** They are chosen by their pictures. */
  large?: boolean
  /** They only say what is seen of something else. */
  small?: boolean
  disabled?: boolean
  press: (value: string) => void
}) {
  const [last, setLast] = useState<string>()
  // The keyboard still gets to these, since they say why they are off.
  const isOff = (one: Tile) => !!one.off && !chosen(one.value)
  // The Tab key stops once here, and the arrows go on from there.
  const stop =
    all.find(({ value }) => value === last) ??
    all.find(({ value }) => chosen(value)) ??
    all.find((one) => !isOff(one)) ??
    all[0]
  function onKeyDown(e: KeyboardEvent<HTMLDivElement>) {
    const here = document.activeElement as HTMLElement
    const tiles = [...e.currentTarget.querySelectorAll<HTMLElement>('[role]:not(:disabled)')]
    const at = tiles.indexOf(here)
    if (at < 0) return
    const step = { ArrowRight: 1, ArrowLeft: -1 }[e.key]
    const down = { ArrowDown: 1, ArrowUp: -1 }[e.key]
    if (step) tiles[(at + step + tiles.length) % tiles.length]?.focus()
    else if (down) {
      // The nearest one in the row below or above.
      const { offsetTop: top, offsetLeft: left } = here
      const rows = tiles.filter((one) => (one.offsetTop - top) * down > 0)
      const far = (one: HTMLElement) =>
        Math.abs(one.offsetTop - top) * 1e4 + Math.abs(one.offsetLeft - left)
      rows.sort((a, b) => far(a) - far(b))[0]?.focus()
    } else return
    e.preventDefault()
  }
  return (
    <div
      className={'tiles' + (large ? ' large' : small ? ' small' : '')}
      role={many ? 'group' : 'radiogroup'}
      aria-label={label}
      onKeyDown={onKeyDown}
    >
      {all.map((one) => {
        const { value, name, about, picture, turn, more, off } = one
        const goes = value === stop?.value ? 0 : -1
        const tile = (
          <button
            key={value}
            role={many ? 'checkbox' : 'radio'}
            aria-checked={chosen(value)}
            disabled={disabled}
            aria-disabled={isOff(one) || undefined}
            tabIndex={goes}
            onFocus={() => setLast(value)}
            {...hint(off)}
            onClick={() => isOff(one) || press(value)}
          >
            {picture}
            <span className="t-strong name">{name}</span>
            {about && <span className="t-small muted">{about}</span>}
            {chosen(value) && !small && <Icon name="check" />}
          </button>
        )
        // The button can come later, and the keyboard must stay where it is.
        return large ? (
          <div key={value} className="tile">
            {tile}
            {turn && (
              <button
                className="turn"
                aria-label={`Turn ${name} around`}
                tabIndex={goes}
                {...hint(TURN)}
                onClick={turn}
              >
                <Icon name="model" />
              </button>
            )}
            {more}
          </div>
        ) : (
          tile
        )
      })}
    </div>
  )
}

/** How many tiles there are at once before there is a search. */
export const FEW = 24
/** A part with tiles. If there are many, it shows some of them and finds the others. */
export function Choices({
  title,
  icon,
  about,
  find,
  few = FEW,
  tools,
  bar,
  seen,
  every,
  ...tiles
}: Parameters<typeof Tiles>[0] & {
  title: string
  icon?: IconName
  about?: ReactNode
  /** What the search says that it finds. Without it, there is none. */
  find?: string
  /** How many there are before the button for more. */
  few?: number
  /** What stands before the search. */
  tools?: ReactNode
  /** What else limits the tiles, above them. */
  bar?: ReactNode
  /** Which of many are never behind the button for more, if not the chosen ones. */
  seen?: (value: string) => boolean
  /** A button for all that were searched for. */
  every?: (found: string[]) => ReactNode
}) {
  const [query, setQuery] = useState('')
  const [most, setMost] = useState(few)
  const { all, press } = tiles
  const first = seen ?? tiles.chosen
  // What is or was chosen can always be seen, so nothing moves when it is pressed.
  const [stay, setStay] = useState(() => all.map(({ value }) => value).filter(first))
  const wanted = query.trim().toLowerCase()
  const found = all.filter(({ name, about, words }) =>
    isFound([name, words, about].join('\n'), wanted),
  )
  const some = found.filter(({ value }, i) => i < most || first(value) || stay.includes(value))
  return (
    <Part
      title={title}
      icon={icon}
      about={about}
      aside={
        <>
          {tools}
          {find && all.length > FEW && <Find text={find} value={query} set={setQuery} />}
        </>
      }
    >
      {bar}
      {wanted && every?.(found.map(({ value }) => value))}
      {some.length > 0 && (
        <Tiles
          {...tiles}
          all={some}
          press={(value) => {
            setStay([...stay, value])
            press(value)
          }}
        />
      )}
      {wanted && !some.length && (
        <p className="t-small muted more" role="status">
          Nothing has this name.
        </p>
      )}
      {found.length > some.length && (
        <button className="at-btn t-small more" onClick={() => setMost(most + FEW)}>
          Show more ({(found.length - some.length).toLocaleString('en-US')})
        </button>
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

/** One of a few words, where tiles would take too much room. */
export function Select({
  label,
  value,
  all,
  disabled,
  set,
}: {
  label: string
  value: string
  all: [string, string][]
  disabled?: boolean
  set: (value: string) => void
}) {
  return (
    <select
      className="t-small"
      aria-label={label}
      value={value}
      disabled={disabled}
      onChange={(e) => set(e.currentTarget.value)}
    >
      {all.map(([value, text]) => (
        <option key={value} value={value}>
          {text}
        </option>
      ))}
    </select>
  )
}

/** React only knows the event of every step, and this one comes when the person is done. */
export const settled =
  (done: (value: string) => void): RefCallback<HTMLInputElement> =>
  (el) => {
    if (!el) return
    const change = () => done(el.value)
    el.addEventListener('change', change)
    return () => el.removeEventListener('change', change)
  }
