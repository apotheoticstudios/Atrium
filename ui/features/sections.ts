import { useCallback, useEffect, useRef, useState } from 'react'
import type { Desk, Section } from '../requests'
import type { Row, Target } from '../types'
import { failure } from './failure'
import type { Note } from './Notice'

/** One line of the mod list: a heading or a mod. */
export type Line = { section: Section; row?: undefined } | { row: Row; section?: undefined }
type Family = (row: Row) => string

/** Puts each heading in front of its mod. Those without one come last. */
export function layout(rows: Row[], sections: Section[], family: Family): Line[] {
  const waiting = new Map<string, Line[]>()
  const last: Line[] = []
  const here = new Set(sections.length ? rows.map(family) : [])
  for (const section of sections) {
    const { before } = section
    if (before === null || !here.has(before)) last.push({ section })
    else if (waiting.has(before)) waiting.get(before)!.push({ section })
    else waiting.set(before, [{ section }])
  }
  if (!sections.length) return rows.map((row) => ({ row }))
  return [...rows.flatMap((row) => [...(waiting.get(family(row)) ?? []), { row }]), ...last]
}
/** What the library keeps of these lines. */
export function split(lines: Line[], family: Family) {
  const rows = lines.flatMap(({ row }) => (row ? [row] : []))
  const sections: Section[] = []
  let before: string | null = null
  for (const line of [...lines].reverse()) {
    if (line.row) before = family(line.row)
    else sections.unshift({ ...line.section, before })
  }
  return { rows, sections }
}

/** The end of what moves together: a mod, or a heading with all of its mods. */
export function endOf(lines: Line[], at: number) {
  if (lines[at].row) return at + 1
  const next = lines.findIndex((line, i) => i > at && line.section)
  return next < 0 ? lines.length : next
}
/** Where something lands that is let go in front of `gap`, or null if it stays where it is. */
export function landing(lines: Line[], from: number, gap: number) {
  let to = gap
  if (lines[from].section) {
    // A section never lands inside of another one, which would lose mods to it.
    const between = [...lines.keys()].filter((i) => lines[i].section).concat(lines.length)
    to = between.reduce((best, i) => (Math.abs(i - gap) < Math.abs(best - gap) ? i : best))
  } else if (gap > 0 && lines[gap - 1].section?.closed) to = endOf(lines, gap - 1)
  return to >= from && to <= endOf(lines, from) ? null : to
}
/** Where Alt and a key take it, past everything that is closed. */
export function step(lines: Line[], from: number, key: string) {
  const end = endOf(lines, from)
  const stops: number[] = []
  let closed = !!lines[from].section
  for (const [i, { section }] of lines.entries()) {
    if (section || !closed) stops.push(i)
    if (section) closed = section.closed || !!lines[from].section
  }
  stops.push(lines.length)
  const to = {
    ArrowUp: stops.filter((i) => i < from).at(-1),
    ArrowDown: stops.find((i) => i > end),
    Home: stops[0],
    End: stops.at(-1),
  }[key]
  return to === undefined || (to >= from && to <= end) ? null : to
}
/** Moves it in front of `gap`, and says where it is then. */
export function moveLine(lines: Line[], from: number, gap: number) {
  const rest = [...lines]
  const own = rest.splice(from, endOf(lines, from) - from)
  const at = gap > from ? gap - own.length : gap
  rest.splice(at, 0, ...own)
  return { lines: rest, at }
}

/** The headings of the open profile, which are undefined until they are there. */
export function useSections({
  desk,
  profile,
  save,
  show,
}: {
  desk: Desk | undefined
  profile: Target | undefined
  save: () => Promise<Target>
  show: (note: Note) => void
}) {
  const [known, setKnown] = useState<{ id: string; sections: Section[] }>()
  const now = useRef(known)
  const set = useCallback((next: typeof known) => {
    now.current = next
    setKnown(next)
  }, [])
  const turn = useRef(0)
  const writing = useRef(false)
  const { id, revision } = profile ?? {}
  const [again, setAgain] = useState(0)
  useEffect(() => {
    if (!desk || !id) return
    let wanted = true
    const tell = (sections: Section[]) => {
      // What the person just did is newer than this answer.
      if (wanted && !writing.current) set({ id, sections })
    }
    desk.ask('sections', { profileId: id }).then(tell, () => {
      // The list works without them.
    })
    return () => {
      wanted = false
    }
  }, [desk, id, revision, again, set])

  const write = useCallback(
    async (sections: Section[]) => {
      const own = ++turn.current
      const { id } = now.current!
      set({ id, sections })
      writing.current = true
      try {
        for (let tries = 0; ; tries++) {
          const target = await save()
          // Only the last one counts.
          if (own !== turn.current) return
          if (target.id !== id) break
          try {
            await desk!.ask('setSections', { target, sections })
            break
          } catch (err) {
            // Another change of the profile got in between.
            if (failure(err).code !== 'STALE_PROFILE' || tries === 2) throw err
          }
        }
      } catch (err) {
        if (own === turn.current)
          show({ kind: 'cross', title: 'Sections not saved', text: failure(err).message })
      }
      if (own !== turn.current) return
      writing.current = false
      setAgain((n) => n + 1)
    },
    [desk, save, set, show],
  )
  return {
    sections: known?.id === id ? known?.sections : undefined,
    /** The same without waiting for React. */
    latest: () => (now.current?.id === id ? now.current?.sections : undefined),
    write,
  }
}
