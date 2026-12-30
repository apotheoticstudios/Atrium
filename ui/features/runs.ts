import { useEffect, useRef, useState } from 'react'
import type { Event, OpenRun } from '../history'
import type { Desk } from '../requests'
import { eventWords, isBad } from './history'
import type { Note } from './Notice'
import { count } from './words'

/** The programs that run now. Says so when one of them ends badly. */
export function useRuns(
  desk: Desk | undefined,
  show: (note: Note) => void,
  open: (event: Event) => void,
  /** Answers true if it takes care of a run that ended. */
  took: (event: Event) => boolean,
) {
  const [runs, setRuns] = useState<OpenRun[]>([])
  const latest = useRef({ show, open, took })
  latest.current = { show, open, took }
  /** Runs that are over. Atrium can still be busy with their record. */
  const over = useRef(new Set<number>())
  useEffect(() => {
    if (!desk) return
    let wanted = true
    const read = () =>
      desk.ask('openRuns').then(
        (runs) => wanted && setRuns(runs.filter(({ id }) => !over.current.has(id))),
        () => undefined,
      )
    async function ended(event: Event) {
      if (latest.current.took(event) || !isBad(event)) return
      const report = await desk!.ask('runReport', { id: event.id }).catch(() => undefined)
      if (!wanted) return
      const { title, state } = eventWords(event)
      const cause = report?.causes[0]?.text ?? event.details.meaning ?? 'Atrium found no cause.'
      latest.current.show({
        kind: 'cross',
        title: `${event.subject}: ${state ?? title}`,
        text: cause + (event.details.output ? ' Its output stays as it was.' : ''),
        actions: [{ label: 'Show report', go: () => latest.current.open(event) }],
      })
    }
    void read()
    const sub = desk.runs((event) => {
      if (event) over.current.add(event.id)
      void read()
      if (event) void ended(event)
    })
    return () => {
      wanted = false
      void sub.then((stop) => stop())
    }
  }, [desk])
  return runs
}

/** Says so when something else starts Skyrim while mods that are off or deleted are still in it. */
export function useOutside(desk: Desk | undefined, off: number, show: (note: Note) => void) {
  useEffect(() => {
    if (!desk || !off) return
    let wanted = true
    let before = true
    async function look() {
      const now = await desk!.playing().catch(() => before)
      if (wanted && now && !before)
        show({
          kind: 'warning',
          title: `Skyrim started with ${count(off, 'mod')} that ${off === 1 ? 'is' : 'are'} off or deleted`,
          text: `Close it and press Launch. Atrium then takes ${off === 1 ? 'it' : 'them'} out first.`,
        })
      before = now
    }
    void look()
    const timer = setInterval(look, 5000)
    return () => {
      wanted = false
      clearInterval(timer)
    }
  }, [desk, off, show])
}
