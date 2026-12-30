import {
  useCallback,
  useEffect,
  useImperativeHandle,
  useMemo,
  useRef,
  useState,
  type CSSProperties,
  type ReactNode,
  type Ref,
} from 'react'

/** The last line that starts at this height or above it. */
function lineAt(tops: number[], height: number) {
  let from = 0
  let to = tops.length - 1
  while (from < to) {
    const middle = Math.ceil((from + to) / 2)
    if (tops[middle] <= height) from = middle
    else to = middle - 1
  }
  return from
}
/** It draws again after this many pixels, and has more than that ready on both sides. */
const STEP = 200
const SPARE = 600

export type LinesApi = {
  /** Scrolls until this line is in view. */
  show: (at: number) => void
}
/** What a line needs to be in its place. */
export type Placed = { 'data-line': number; style: CSSProperties }

/**
 * The lines of a table that can have tens of thousands. Only those near the view are there, and the
 * one that has the focus. What scrolls is the element around it, with a head that stays on top.
 */
export function Lines({
  heights,
  api,
  children,
}: {
  heights: number[]
  api?: Ref<LinesApi>
  children: (at: number, placed: Placed) => ReactNode
}) {
  const own = useRef<HTMLDivElement>(null)
  const [view, setView] = useState({ top: 0, height: STEP })
  const [focus, setFocus] = useState(-1)
  const tops = useMemo(() => {
    let end = 0
    return [0, ...heights.map((height) => (end += height))]
  }, [heights])
  const look = useCallback(() => {
    const { scrollTop, clientHeight } = own.current!.parentElement!
    const top = Math.floor(scrollTop / STEP) * STEP
    const height = Math.ceil(clientHeight / STEP) * STEP
    setView((old) => (old.top === top && old.height === height ? old : { top, height }))
  }, [])
  // Something else can have changed the room for them.
  useEffect(look)
  useEffect(() => {
    const box = own.current!.parentElement!
    box.addEventListener('scroll', look, { passive: true })
    window.addEventListener('resize', look)
    return () => {
      box.removeEventListener('scroll', look)
      window.removeEventListener('resize', look)
    }
  }, [look])
  useImperativeHandle(api, () => ({
    show(at) {
      const box = own.current!.parentElement!
      const from = own.current!.getBoundingClientRect().top - box.getBoundingClientRect().top
      const head = from + box.scrollTop
      const least = tops[at + 1] + head - box.clientHeight
      if (tops[at] < box.scrollTop) box.scrollTop = tops[at]
      else if (box.scrollTop < least) box.scrollTop = least
      look()
    },
  }))
  const count = heights.length
  // A list that got shorter scrolls back a moment later.
  const top = Math.min(view.top, tops[count] - view.height)
  const from = lineAt(tops, top - SPARE)
  const to = Math.min(count, lineAt(tops, top + STEP + view.height + SPARE) + 1)
  const drawn = Array.from({ length: Math.max(0, to - from) }, (_, i) => from + i)
  if (focus >= 0 && focus < from) drawn.unshift(focus)
  if (focus >= to && focus < count) drawn.push(focus)
  return (
    <div
      ref={own}
      className="at-drawn"
      role="rowgroup"
      style={{ height: tops[count] }}
      onFocus={(e) => {
        const line = e.target.closest<HTMLElement>('[data-line]')
        if (line) setFocus(Number(line.dataset.line))
      }}
      onBlur={(e) => {
        if (!e.currentTarget.contains(e.relatedTarget)) setFocus(-1)
      }}
    >
      {drawn.map((at) =>
        children(at, { 'data-line': at, style: { top: tops[at], height: heights[at] } }),
      )}
    </div>
  )
}
