import {
  useMemo,
  useRef,
  useState,
  type KeyboardEvent,
  type PointerEvent,
  type RefObject,
} from 'react'

const index = (el: Element) => Number(el.closest<HTMLElement>('[data-i]')!.dataset.i)

/** Moves rows by their grip, or with Alt and the arrow keys. Rows carry their place in `data-i`. */
export function useDrag(
  table: RefObject<HTMLElement | null>,
  size: number,
  /** Can say where the row is now, if that is not `to`. */
  move: (from: number, to: number, byKey: boolean) => number | void,
  /** For rows that cannot go everywhere. A gap is the place in front of the row with its number. */
  own?: {
    land: (from: number, gap: number) => number | null
    step: (from: number, key: string) => number | null
  },
) {
  /** The row that the dragged one would land in front of. */
  const [landing, setLanding] = useState<number | null>(null)
  const latest = useRef({ size, move, own })
  latest.current = { size, move, own }
  const from = useRef<number | null>(null)
  // These stay the same, so that a row does not have to draw again.
  const grip = useMemo(() => {
    let at = { clientX: 0, clientY: 0 }
    let frame = 0
    let last = 0
    function over(e: typeof at) {
      const row = document
        .elementFromPoint(e.clientX, e.clientY)
        ?.closest<HTMLElement>('.at-mod[data-i]')
      if (!row || !table.current?.contains(row)) return null
      const box = row.getBoundingClientRect()
      const to = index(row) + Number(e.clientY > box.top + box.height / 2)
      if (latest.current.own) return latest.current.own.land(from.current!, to)
      // Right before or behind itself is where it is already.
      return to === from.current || to === from.current! + 1 ? null : to
    }
    /** At an edge the list scrolls until the pointer leaves it, and faster further out. */
    function roll(now: number) {
      frame = 0
      if (from.current === null || !table.current) return
      const { top, bottom } = table.current.getBoundingClientRect()
      const out = Math.min(0, at.clientY - top - 50) || Math.max(0, at.clientY - bottom + 26)
      if (out) {
        const speed = Math.sign(out) * Math.min(8, (Math.abs(out) / 25) ** 1.5)
        if (last) table.current.scrollBy(0, speed * (now - last))
        last = now
        frame = requestAnimationFrame(roll)
      }
      setLanding(over(at))
    }
    const stop = () => {
      cancelAnimationFrame(frame)
      frame = 0
      from.current = null
      setLanding(null)
    }
    return {
      onPointerDown(e: PointerEvent<HTMLElement>) {
        if (e.button !== 0 || !e.isPrimary) return
        e.currentTarget.focus({ preventScroll: true })
        e.currentTarget.setPointerCapture(e.pointerId)
        from.current = index(e.currentTarget)
      },
      onPointerMove(e: PointerEvent<HTMLElement>) {
        if (from.current === null) return
        at = { clientX: e.clientX, clientY: e.clientY }
        if (frame) return
        last = 0
        frame = requestAnimationFrame(roll)
      },
      onPointerUp(e: PointerEvent<HTMLElement>) {
        const start = from.current
        if (start === null) return
        const to = over(e)
        stop()
        if (to !== null) latest.current.move(start, to > start ? to - 1 : to, false)
      },
      onLostPointerCapture: stop,
      onPointerCancel: stop,
      onKeyDown(e: KeyboardEvent<HTMLElement>) {
        if (e.key === 'Escape') return stop()
        const at = index(e.currentTarget)
        const last = latest.current.size - 1
        let to = { ArrowUp: at - 1, ArrowDown: at + 1, Home: 0, End: last }[e.key]
        if (!e.altKey || to === undefined) return
        e.preventDefault()
        if (latest.current.own) {
          const gap = latest.current.own.step(at, e.key)
          if (gap === null) return
          to = gap > at ? gap - 1 : gap
        }
        if (to < 0 || to > last || to === at) return
        const place = latest.current.move(at, to, true) ?? to
        requestAnimationFrame(() => {
          const row = table.current?.querySelector(`.at-mod[data-i="${place}"]`)
          row?.querySelector<HTMLElement>('.at-grip')?.focus()
          row?.scrollIntoView?.({ block: 'nearest' })
        })
      },
    }
  }, [table])
  return { landing, grip }
}
export type Grip = ReturnType<typeof useDrag>['grip']
/** The line where a row will land, also behind the last one. */
export const land = (landing: number | null, i: number, size: number) =>
  landing === i ? ' landing' : landing === size && i === size - 1 ? ' landing end' : ''
