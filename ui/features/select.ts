import { useState, type KeyboardEvent, type RefObject } from 'react'

type Keys = { shiftKey?: boolean; ctrlKey?: boolean; metaKey?: boolean }

/** Picks rows as Explorer does. Rows carry their id in `data-id`. */
export function useSelect(
  table: RefObject<HTMLElement | null>,
  /** The ids of all rows on screen, in order. */
  visible: string[],
  /** One row is always picked, the first one if nothing else is. */
  always = false,
) {
  const [picked, setPicked] = useState<Set<string>>(new Set())
  const [from, setFrom] = useState<string>()
  const own = visible.filter((id) => picked.has(id))
  const chosen = new Set(always && !own.length ? visible.slice(0, 1) : own)
  const start = from !== undefined && visible.includes(from) ? from : (own[0] ?? visible[0])

  function focus(id: string) {
    requestAnimationFrame(() => {
      const row = table.current?.querySelector<HTMLElement>(`[data-id="${CSS.escape(id)}"]`)
      row?.focus()
      row?.scrollIntoView?.({ block: 'nearest' })
    })
  }
  function pick(id: string, e: Keys = {}) {
    if (e.shiftKey && start !== undefined) {
      const [a, b] = [visible.indexOf(start), visible.indexOf(id)].sort((x, y) => x - y)
      setPicked(new Set(visible.slice(a, b + 1)))
      setFrom(start)
      return
    }
    const more = e.ctrlKey || e.metaKey
    const next = new Set(more ? chosen : [])
    const off = chosen.has(id) && (more || chosen.size === 1) && !(always && chosen.size === 1)
    if (off) next.delete(id)
    else next.add(id)
    setPicked(next)
    setFrom(id)
  }
  function onKeyDown(e: KeyboardEvent<HTMLElement>) {
    const { id } = (e.target as HTMLElement).dataset
    if (id === undefined) return
    const step = { ArrowDown: 1, ArrowUp: -1 }[e.key]
    if (step) {
      const next = visible[visible.indexOf(id) + step]
      if (next !== undefined) {
        if (e.shiftKey) pick(next, e)
        else {
          setPicked(new Set([next]))
          setFrom(next)
        }
        focus(next)
      }
    } else if (e.key === ' ') pick(id, { ctrlKey: true })
    else if (e.key === 'Escape') setPicked(new Set())
    else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'a') setPicked(new Set(visible))
    else return
    e.preventDefault()
  }
  return { chosen, setPicked, pick, focus, onKeyDown, /** The one that Tab goes to. */ start }
}
