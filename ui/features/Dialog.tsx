import {
  useEffect,
  useId,
  useLayoutEffect,
  useRef,
  type KeyboardEvent,
  type ReactNode,
} from 'react'
import { createPortal } from 'react-dom'
import type { Progress } from '../types'
import { hint } from './Hint'
import type { Task } from './task'

export function Dialog({
  title,
  beside,
  className = '',
  locked = false,
  close,
  children,
}: {
  title: string
  /** Stands in one line with the title. */
  beside?: ReactNode
  className?: string
  /** Escape does nothing while work is running. */
  locked?: boolean
  close: () => void
  children: ReactNode
}) {
  const dialog = useRef<HTMLDialogElement>(null)
  const id = useId()
  const heading = (
    <h2 className="t-title" id={id}>
      {title}
    </h2>
  )
  // A dialog only returns focus if it closes before React removes it.
  useLayoutEffect(() => {
    const d = dialog.current!
    d.showModal()
    // The cursor is at the end of a text, but it reads from its start.
    if (document.activeElement instanceof HTMLInputElement) document.activeElement.scrollLeft = 0
    return () => d.close()
  }, [])
  return (
    <dialog
      ref={dialog}
      className={'at-dialog ' + className}
      aria-labelledby={id}
      onCancel={(e) => {
        // A file input sends this too.
        if (e.target !== e.currentTarget) return
        e.preventDefault()
        if (!locked) close()
      }}
    >
      {beside === undefined ? (
        heading
      ) : (
        <header>
          {heading}
          {beside}
        </header>
      )}
      {children}
    </dialog>
  )
}

/** Asks before something that cannot be taken back. */
export function Confirm({
  title,
  action,
  busy = false,
  error,
  more,
  task,
  go,
  close,
  children,
}: {
  title: string
  action: string
  busy?: boolean
  error?: string
  /** Stands below the text. */
  more?: ReactNode
  /** Shows how far this is, and Cancel then stops it. */
  task?: Task
  go: () => void
  close: () => void
  children: ReactNode
}) {
  const progress = task?.progress
  return (
    <Dialog title={title} className="at-prof gone" close={close} locked={busy || !!progress}>
      {progress ? <Bar {...progress} /> : <p className="t-body">{children}</p>}
      {!progress && more}
      {error && (
        <p className="at-fail2 t-small" role="alert">
          {error}
        </p>
      )}
      <footer>
        <button
          className="at-btn t-strong quiet cancel"
          disabled={busy || (progress && (task!.stopping || !progress.cancellable))}
          onClick={progress ? task!.stop : close}
        >
          Cancel
        </button>
        {!progress && (
          <button className="at-btn t-strong primary" disabled={busy} onClick={go}>
            {action}
          </button>
        )}
      </footer>
    </Dialog>
  )
}

/** How far something is that takes long. */
export const Bar = ({ stage, done, total, left }: Progress & { left?: string }) => (
  <div className="at-work" role="status">
    <span className="t-small">{stage}</span>
    {/* Nobody wants to hear every second. */}
    {left && (
      <span className="left t-small muted" aria-live="off">
        {left}
      </span>
    )}
    <div className="at-track">
      <i style={{ width: total ? (done / total) * 100 + '%' : 0 }} />
    </div>
  </div>
)

export type Item = {
  label: string
  /** Shown at the right. */
  hint?: string
  /** Makes it one of several to choose from. */
  checked?: boolean
  disabled?: boolean
  title?: string
  go: () => void
}
export type MenuAt = {
  /** Gets the focus back. The menu opens below it unless there is a point. */
  anchor: HTMLElement
  x?: number
  y?: number
}

/** Where a right-click or the menu key wants its menu. */
export function menuAt(e: { clientX: number; clientY: number }, row: Element, focus: HTMLElement) {
  const box = row.getBoundingClientRect()
  return { anchor: focus, x: e.clientX || box.left + 130, y: e.clientY || box.bottom }
}

export function Menu({
  at,
  label,
  id,
  items,
  close,
}: {
  at: MenuAt
  label: string
  id?: string
  /** A null draws a line. */
  items: (Item | null)[]
  close: () => void
}) {
  const menu = useRef<HTMLDivElement>(null)
  const plain = items.every((item) => item?.checked === undefined)
  useLayoutEffect(() => {
    const box = menu.current!
    const from = at.anchor.getBoundingClientRect()
    const left = at.x ?? from.left
    const below = at.y ?? from.bottom + 2
    const fits = below + box.offsetHeight <= innerHeight - 8
    const top = fits ? below : (at.y ?? from.top - 2) - box.offsetHeight
    box.style.left = Math.max(8, Math.min(left, innerWidth - box.offsetWidth - 8)) + 'px'
    box.style.top = Math.max(8, top) + 'px'
    const first =
      box.querySelector<HTMLElement>('[aria-checked=true]') ??
      box.querySelector<HTMLElement>('button:not(:disabled)')
    first?.focus()
  }, [at])
  useEffect(() => {
    const outside = (e: Event) => {
      const target = e.target as Node
      // A press on the button that opened it closes it there.
      if (!menu.current?.contains(target) && !at.anchor.contains(target)) close()
    }
    document.addEventListener('pointerdown', outside)
    window.addEventListener('resize', close)
    return () => {
      document.removeEventListener('pointerdown', outside)
      window.removeEventListener('resize', close)
    }
  }, [at, close])
  function onKeyDown(e: KeyboardEvent) {
    const step = { ArrowDown: 1, ArrowUp: -1 }[e.key]
    if (step) {
      const all = [...menu.current!.querySelectorAll<HTMLElement>('button:not(:disabled)')]
      const next = all.indexOf(document.activeElement as HTMLElement) + step
      all[(next + all.length) % all.length]?.focus()
    } else if (e.key === 'Escape' || e.key === 'Tab') {
      close()
      at.anchor.focus()
    } else return
    e.preventDefault()
    e.stopPropagation()
  }
  // Lists contain their layout, and a fixed box inside of one would be placed by it.
  const host = at.anchor.closest('dialog, .at-app') ?? document.body
  return createPortal(
    <div
      ref={menu}
      id={id}
      className={'at-menu' + (plain ? ' plain' : '')}
      role="menu"
      aria-label={label}
      onKeyDown={onKeyDown}
      // It is inside of a row for React, which must not take these.
      onClick={(e) => e.stopPropagation()}
      onContextMenu={(e) => e.preventDefault()}
    >
      {items.map((item, i) =>
        item ? (
          <button
            key={i}
            className="at-side t-small"
            role={item.checked === undefined ? 'menuitem' : 'menuitemradio'}
            aria-checked={item.checked}
            disabled={item.disabled}
            {...hint(item.title)}
            onClick={() => {
              close()
              at.anchor.focus()
              item.go()
            }}
          >
            <span>{item.label}</span>
            {item.hint !== undefined && <i>{item.hint}</i>}
          </button>
        ) : (
          <hr key={i} />
        ),
      )}
    </div>,
    host,
  )
}
