import { Fragment, type FocusEvent, type KeyboardEvent } from 'react'
import { Icon, type IconName } from '../icons'
import { hint } from './Hint'

export type Worst = { icon: IconName; name: string; color: string }

/** For the element around the lines: the arrows, Home and End go through them. Tab comes to the open
 * one and leaves them all, since there can be hundreds. */
export const railKeys = { onKeyDown, onFocus }

function onFocus({ currentTarget: all, relatedTarget: from, target }: FocusEvent<HTMLElement>) {
  if (all.contains(from) || !target.matches(':focus-visible')) return
  all.querySelector<HTMLElement>('[aria-current=true]')?.focus()
}

function onKeyDown(e: KeyboardEvent<HTMLElement>) {
  const all = [...e.currentTarget.querySelectorAll<HTMLElement>('button:not(:disabled)')]
  const at = all.indexOf(document.activeElement as HTMLElement)
  if (at < 0 || e.altKey || e.ctrlKey || e.metaKey) return
  if (e.key === 'Tab') {
    // From there, the browser itself goes on to what comes next.
    all.at(e.shiftKey ? 0 : -1)!.focus({ preventScroll: true })
    return
  }
  const to = { ArrowDown: at + 1, ArrowUp: at - 1, Home: 0, End: all.length - 1 }[e.key]
  if (to === undefined) return
  e.preventDefault()
  all[to]?.focus()
}

/** `CraftingInventoryExtender` can go on in the next line at its words, not in the middle of one. */
const PARTS = /(?<=[\p{Ll}\d])(?=\p{Lu})|(?<=_)/u
export const inParts = (name: string) =>
  name.split(PARTS).map((part, i) => (
    <Fragment key={i}>
      {i > 0 && <wbr />}
      {part}
    </Fragment>
  ))

/** One of the lines at the left of a page that say what the list beside them shows. */
export function RailLine({
  name,
  icon,
  about,
  here,
  quiet = false,
  own = false,
  worst,
  end,
  go,
}: {
  name: string
  /** What kind of thing it is. */
  icon?: IconName
  about?: string
  /** The list shows this one. */
  here: boolean
  quiet?: boolean
  /** The user has changed something in it. */
  own?: boolean
  /** The sign of the worst thing in it. */
  worst?: Worst
  /** What stands at its end, such as a number. */
  end?: string
  go: () => void
}) {
  return (
    <button
      className={'ln' + (quiet ? ' quiet' : '') + (own ? ' own' : '')}
      {...hint(about)}
      aria-current={here}
      onClick={go}
    >
      {icon && <Icon name={icon} className="sign" />}
      <span>{inParts(name)}</span>
      {worst && (
        <b className={worst.color} data-hint={worst.name}>
          <Icon name={worst.icon} />
          <span className="sr">{worst.name}</span>
        </b>
      )}
      {end && <i>{end}</i>}
    </button>
  )
}
